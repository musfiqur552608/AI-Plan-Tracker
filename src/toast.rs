//! Windows notifications, sent under the tracker's own name.

use crate::alerts::Alert;
use windows::{
    Data::Xml::Dom::XmlDocument,
    UI::Notifications::{ToastNotification, ToastNotificationManager},
    core::HSTRING,
};
use winreg::{RegKey, enums::HKEY_CURRENT_USER};

const APP_ID: &str = "PlanTracker.AIPlans";
const NAME: &str = "আমার AI প্ল্যান";

/// A program without an installer gets its notification name from here. Current user only.
pub fn register() {
    let key = format!(r"Software\Classes\AppUserModelId\{APP_ID}");
    let written = RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey(&key)
        .and_then(|(key, _)| key.set_value("DisplayName", &NAME));
    if let Err(e) = written {
        eprintln!("নোটিফিকেশনের নাম লেখা যায়নি: {e}");
    }
}

/// Shows one notification; clicking it opens `open` in the browser.
pub fn show(alert: &Alert, open: &str) -> Result<(), String> {
    let sent = || -> windows::core::Result<()> {
        let doc = XmlDocument::new()?;
        doc.LoadXml(&HSTRING::from(xml(alert, open)))?;
        let toast = ToastNotification::CreateToastNotification(&doc)?;
        ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(APP_ID))?.Show(&toast)
    };
    sent().map_err(|e| e.message().to_string())
}

pub fn xml(alert: &Alert, open: &str) -> String {
    let text = |s: &str| if s.is_empty() { String::new() } else { format!("<text>{}</text>", escape(s)) };
    format!(
        "<toast launch=\"{}\" activationType=\"protocol\"><visual><binding template=\"ToastGeneric\">{}{}</binding></visual></toast>",
        escape(open),
        text(&alert.title),
        text(&alert.body)
    )
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;")
}
