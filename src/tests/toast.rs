use crate::alerts::Alert;
use crate::toast::xml;

#[test]
fn toast_text_is_escaped_and_clicking_opens_the_site() {
    let alert = Alert { title: "Claude & <Opus>".into(), body: "\"reset\" 3:39\u{a0}pm".into() };
    assert_eq!(
        xml(&alert, "http://127.0.0.1:4780/"),
        "<toast launch=\"http://127.0.0.1:4780/\" activationType=\"protocol\"><visual><binding template=\"ToastGeneric\">\
         <text>Claude &amp; &lt;Opus&gt;</text><text>&quot;reset&quot; 3:39\u{a0}pm</text></binding></visual></toast>"
    );
}

#[test]
fn an_empty_body_is_left_out() {
    let alert = Alert { title: "আজ Claude renew".into(), body: String::new() };
    assert!(!xml(&alert, "http://127.0.0.1:4780/").contains("<text></text>"));
}

