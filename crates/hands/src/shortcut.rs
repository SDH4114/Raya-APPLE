//! A shortcut that works in every app, on Wayland. No program sees keys that are meant for another there, so the desktop is
//! asked for it, which asks the user once. KDE, Hyprland and GNOME from 48 on can do it.

use anyhow::{Context, Result, bail};
use atspi::zbus::{
    Connection, Proxy,
    zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value},
};
use futures_lite::{StreamExt, future::block_on, stream};
use std::{
    collections::HashMap,
    sync::{
        Mutex,
        atomic::{AtomicU32, Ordering::Relaxed},
    },
};

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PLACE: &str = "/org/freedesktop/portal/desktop";
const SHORTCUTS: &str = "org.freedesktop.portal.GlobalShortcuts";

type Options<'a> = HashMap<&'a str, Value<'a>>;

/// The one that is in use. A new one replaces it.
static CURRENT: Mutex<Option<Connection>> = Mutex::new(None);

/// Asks for the shortcut, says with `on_ready` that it works, and calls `on_key` when it goes down and when it goes up.
/// Comes back when it can't be had, or once another one was asked for.
pub fn watch_shortcut(keys: &str, about: &str, on_ready: impl FnOnce(), on_key: impl Fn(bool)) -> Result<()> {
    block_on(async {
        let bus = Connection::session().await?;
        let old = CURRENT.lock().unwrap_or_else(|e| e.into_inner()).replace(bus.clone());
        if let Some(old) = old {
            // Its shortcut goes with it.
            let _ = old.close().await;
        }
        // Programs outside of Flatpak have to say who they are. Older desktops don't ask.
        let registry = Proxy::new(&bus, PORTAL, PLACE, "org.freedesktop.host.portal.Registry").await?;
        let _ = registry.call_method("Register", &("raya", Options::new())).await;

        let portal = Proxy::new(&bus, PORTAL, PLACE, SHORTCUTS).await?;
        let made = ask(&bus, async |token: &str| {
            let options = Options::from([("handle_token", Value::from(token)), ("session_handle_token", "raya".into())]);
            portal.call_method("CreateSession", &(options,)).await.map(|_| ())
        })
        .await?;
        let session: String = made.get("session_handle").context("The desktop gave no session.")?.try_clone()?.try_into()?;
        let session = ObjectPath::try_from(session)?;

        let mut wish = Options::from([("description", Value::from(about))]);
        let trigger = trigger(keys);
        if let Some(trigger) = &trigger {
            wish.insert("preferred_trigger", trigger.as_str().into());
        }
        let (mut down, mut up) = (portal.receive_signal("Activated").await?, portal.receive_signal("Deactivated").await?);
        // Desktops remember what was chosen for a name. Other keys need another one.
        let bound = ask(&bus, async |token: &str| {
            let options = Options::from([("handle_token", Value::from(token))]);
            portal.call_method("BindShortcuts", &(&session, vec![(keys, wish)], "", options)).await.map(|_| ())
        })
        .await?;
        if bound.get("shortcuts").is_some_and(|s| matches!(&**s, Value::Array(all) if all.is_empty())) {
            bail!("The desktop gave no shortcut.");
        }
        on_ready();
        let mut both = stream::or((&mut down).map(|_| true), (&mut up).map(|_| false));
        while let Some(is_down) = both.next().await {
            on_key(is_down);
        }
        Ok(())
    })
}

/// Portals answer later, with a signal at an address that is known before.
async fn ask(bus: &Connection, call: impl AsyncFnOnce(&str) -> atspi::zbus::Result<()>) -> Result<HashMap<String, OwnedValue>> {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let token = format!("raya{}", COUNT.fetch_add(1, Relaxed));
    let own = bus.unique_name().context("no name")?.trim_start_matches(':').replace('.', "_");
    let place = OwnedObjectPath::try_from(format!("{PLACE}/request/{own}/{token}"))?;
    let request = Proxy::new(bus, PORTAL, place, "org.freedesktop.portal.Request").await?;
    let mut answers = request.receive_signal("Response").await?;
    call(&token).await?;
    let answer = answers.next().await.context("The desktop didn't answer.")?;
    let (code, results): (u32, HashMap<String, OwnedValue>) = answer.body().deserialize()?;
    if code == 0 { Ok(results) } else { bail!("The desktop gave no shortcut.") }
}

/// "ctrl+shift+space" the way the desktops write it: "CTRL+SHIFT+space". What can't be written so is left for the user to choose.
fn trigger(keys: &str) -> Option<String> {
    let mut parts: Vec<&str> = keys.split('+').collect();
    let last = parts.pop()?;
    let mut all = vec![];
    for part in parts {
        all.push(match part.to_lowercase().as_str() {
            "ctrl" | "control" => "CTRL".to_string(),
            "shift" => "SHIFT".into(),
            "alt" => "ALT".into(),
            "super" | "cmd" | "meta" => "LOGO".into(),
            _ => return None,
        });
    }
    let is_function = last.strip_prefix('F').is_some_and(|n| n.parse::<u8>().is_ok());
    all.push(match last {
        "space" | "Space" => "space".into(),
        _ if is_function => last.into(),
        _ => last.strip_prefix("Key").or(last.strip_prefix("Digit")).filter(|k| k.len() == 1)?.to_lowercase(),
    });
    Some(all.join("+"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts_are_written_the_desktops_way() {
        assert_eq!(trigger("ctrl+shift+space").as_deref(), Some("CTRL+SHIFT+space"));
        assert_eq!(trigger("super+KeyR").as_deref(), Some("LOGO+r"));
        assert_eq!(trigger("alt+F9").as_deref(), Some("ALT+F9"));
        assert_eq!(trigger("ctrl+BracketLeft"), None);
    }
}
