//! Only the main window can request an update. Debug builds have no live updater.
//! Keep the offer in Rust so the webview cannot substitute a URL, key or signature.
use super::*;
use tauri_plugin_updater::{Update, UpdaterExt};

#[derive(Default)]
pub struct Offers(Mutex<Option<(String, Update)>>);

#[derive(Serialize)]
pub struct Offer {
    id: String,
    version: String,
}

fn permitted(debug: bool, identifier: &str, label: &str) -> bool {
    !debug && identifier == "com.smarttyper.desktop" && label == "main"
}
#[tauri::command]
pub fn updates_enabled(window: tauri::WebviewWindow) -> bool {
    permitted(
        cfg!(debug_assertions),
        &window.config().identifier,
        window.label(),
    )
}
fn require(window: &tauri::WebviewWindow) -> Result<(), String> {
    if permitted(
        cfg!(debug_assertions),
        &window.config().identifier,
        window.label(),
    ) {
        Ok(())
    } else {
        Err("Updates disabled for this window".into())
    }
}
#[tauri::command]
pub async fn check_update(
    app: AppHandle,
    window: tauri::WebviewWindow,
) -> Result<Option<Offer>, String> {
    require(&window)?;
    let offers = app.state::<Offers>();
    *offers
        .inner()
        .0
        .lock()
        .map_err(|_| "Update state unavailable")? = None;
    let updater = app
        .updater_builder()
        .timeout(Duration::from_secs(120))
        .build()
        .map_err(|_| "Updater unavailable")?;
    let Some(update) = updater.check().await.map_err(|_| "Update check failed")? else {
        return Ok(None);
    };
    if update.download_url.scheme() != "https" || update.signature.trim().is_empty() {
        return Err("Invalid update offer".into());
    }
    let offer = Offer {
        id: random_uuid_v4(),
        version: update.version.clone(),
    };
    *offers
        .inner()
        .0
        .lock()
        .map_err(|_| "Update state unavailable")? = Some((offer.id.clone(), update));
    Ok(Some(offer))
}
#[tauri::command]
pub async fn install_update(
    app: AppHandle,
    window: tauri::WebviewWindow,
    id: String,
) -> Result<(), String> {
    require(&window)?;
    let update = {
        let offers = app.state::<Offers>();
        let mut pending = offers
            .inner()
            .0
            .lock()
            .map_err(|_| "Update state unavailable")?;
        match pending.take() {
            Some((expected, u)) if expected == id => u,
            _ => return Err("Expired update offer".into()),
        }
    };
    // Tauri verifies the downloaded bytes against the embedded key before returning them.
    let bytes = update
        .download(|_, _| {}, || {})
        .await
        .map_err(|_| "Download or signature verification failed")?;
    let gate = app.state::<persistence::Gate>();
    {
        let mut disk = gate.lock().map_err(|_| "Storage unavailable")?;
        disk.writable()?;
        let state = app.state::<AppState>();
        {
            let s = state.lock().map_err(|_| "Storage unavailable")?;
            if !s.pending_asks.is_empty() || s.pending_foreground.is_some() {
                return Err("Close the phrase picker and input form first".into());
            }
        }
        persistence::prepare_exit(&mut disk, &state, false)?;
    }
    // Windows exits from inside the installer. Restore normal writes on failure
    // and on platforms that return after installing.
    let result = update
        .install(bytes)
        .map_err(|_| "Installer failed".to_string());
    gate.lock().map_err(|_| "Storage unavailable")?.closing = false;
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::{engine::general_purpose::STANDARD, Engine};
    use minisign_verify::{PublicKey, Signature};
    const MESSAGE: &[u8] = include_bytes!("../../tools/signing/proof.txt");
    const SIGNATURE: &str = include_str!("../../tools/signing/proof.signature");
    const OLD: &str = include_str!("../../tools/signing/retired.public");
    fn decoded(input: &str) -> String {
        String::from_utf8(STANDARD.decode(input.trim()).unwrap()).unwrap()
    }
    fn verify(key: &str, sig: &str, bytes: &[u8]) -> bool {
        let key = PublicKey::decode(&decoded(key)).unwrap();
        let Ok(sig) = Signature::decode(&decoded(sig)) else {
            return false;
        };
        key.verify(bytes, &sig, true).is_ok()
    }
    #[test]
    fn no_live_updates_in_debug_or_auxiliary_windows() {
        let app = "com.smarttyper.desktop";
        assert!(permitted(false, app, "main"));
        assert!(!permitted(true, app, "main"));
        assert!(!permitted(false, "com.smarttyper.desktop.dev", "main"));
        for w in ["picker", "ask"] {
            assert!(!permitted(false, app, w))
        }
    }
    #[test]
    fn pinned_key_accepts_only_authentic_payload() {
        let config: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let updater = &config["plugins"]["updater"];
        let key = updater["pubkey"].as_str().unwrap();
        assert_ne!(key.trim(), OLD.trim());
        assert!(verify(key, SIGNATURE, MESSAGE));
        assert!(!verify(OLD, SIGNATURE, MESSAGE));
        assert!(!verify(key, SIGNATURE, b"altered"));
        let altered = decoded(SIGNATURE).replace("proof.txt", "other.txt");
        assert!(!verify(key, &STANDARD.encode(altered), MESSAGE));
        // A packet marked with the retired key ID must also fail.
        let old = STANDARD
            .decode(decoded(OLD).lines().nth(1).unwrap())
            .unwrap();
        let wire = decoded(SIGNATURE);
        let line = wire.lines().nth(1).unwrap();
        let mut packet = STANDARD.decode(line).unwrap();
        packet[2..10].copy_from_slice(&old[2..10]);
        assert!(!verify(
            key,
            &STANDARD.encode(wire.replace(line, &STANDARD.encode(packet))),
            MESSAGE
        ));
        assert_eq!(
            updater["endpoints"],
            serde_json::json!(["https://github.com/likhtinr/smart-typer/releases/latest/download/latest.json"])
        );
    }
}
