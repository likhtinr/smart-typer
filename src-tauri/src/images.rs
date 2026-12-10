//! Experimental inline PNGs travel with the rule, including undo, snapshots and exports.
//! Cloning a match on the keyboard thread must not copy the image bytes.
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::sync::{Arc, Mutex, Weak};
#[cfg(windows)]
#[path = "bitmap.rs"]
mod bitmap;

// Autosave sends the whole library. Reuse an already validated, byte-identical
// image without decompressing it on each text edit. Never retain deleted images.
static RECENT: Mutex<Vec<Weak<String>>> = Mutex::new(Vec::new());

#[derive(Clone, Debug)]
pub struct Screenshot(Arc<String>);
impl Serialize for Screenshot {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.0)
    }
}
const INVALID: &str = "Недопустимый PNG или превышен лимит размера скриншота.";
impl<'de> Deserialize<'de> for Screenshot {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        let s = String::deserialize(d)?;
        if s.len() > 4 * 1024 * 1024 {
            return Err(D::Error::custom(INVALID));
        }
        if let Ok(cache) = RECENT.lock() {
            if let Some(hit) = cache
                .iter()
                .filter_map(Weak::upgrade)
                .find(|v| v.as_str() == s)
            {
                return Ok(Self(hit));
            }
        }
        let bytes = STANDARD.decode(&s).map_err(|_| D::Error::custom(INVALID))?;
        let mut decoder = png::Decoder::new(bytes.as_slice());
        decoder.set_limits(png::Limits {
            bytes: 64 * 1024 * 1024,
        });
        decoder.set_ignore_text_chunk(true);
        decoder.set_ignore_iccp_chunk(true);
        let mut reader = decoder.read_info().map_err(|_| D::Error::custom(INVALID))?;
        let info = reader.info();
        if info.width > 4096
            || info.height > 4096
            || info.width * info.height > 12_000_000
            || info.animation_control.is_some()
            || reader.output_buffer_size() > 48_000_000
        {
            return Err(D::Error::custom(INVALID));
        }
        reader
            .next_frame(&mut vec![0; reader.output_buffer_size()])
            .map_err(|_| D::Error::custom(INVALID))?;
        reader.finish().map_err(|_| D::Error::custom(INVALID))?;
        let value = Arc::new(s);
        if let Ok(mut cache) = RECENT.lock() {
            cache.retain(|v| v.strong_count() > 0);
            if cache.len() >= 128 {
                cache.remove(0);
            }
            cache.push(Arc::downgrade(&value));
        }
        Ok(Self(value))
    }
}
pub fn read<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Screenshot>, D::Error> {
    let v = Vec::<Screenshot>::deserialize(d)?;
    if v.len() > 4 {
        return Err(serde::de::Error::custom("Не больше четырёх скриншотов."));
    }
    Ok(v)
}
pub fn check_total(rules: &[super::ShortcutRule]) -> Result<(), String> {
    let size: usize = rules
        .iter()
        .flat_map(|r| &r.screenshots)
        .map(|s| s.0.len())
        .sum();
    if size > 16 * 1024 * 1024 {
        return Err("Общий размер закодированных скриншотов превышает 16 МБ.".into());
    }
    Ok(())
}
#[cfg(test)]
pub fn test_png() -> String {
    let mut bytes = vec![];
    png::Encoder::new(&mut bytes, 1, 1)
        .write_header()
        .unwrap()
        .write_image_data(&[77])
        .unwrap();
    STANDARD.encode(bytes)
}
#[test]
fn rejects_fake_truncated_and_excess_images() {
    let image = test_png();
    for bad in [
        STANDARD.encode(b"not an image"),
        image[..32].to_owned(),
        "https://example.org".into(),
    ] {
        assert!(serde_json::from_value::<Screenshot>(serde_json::json!(bad)).is_err());
    }
    let mut rule = serde_json::json!({"id":"x","trigger":"x","description":"","contents":["hi"],"activation":"!"});
    let old: super::ShortcutRule = serde_json::from_value(rule.clone()).unwrap();
    assert!(serde_json::to_value(old)
        .unwrap()
        .get("screenshots")
        .is_none());
    rule["screenshots"] = serde_json::json!(vec![image; 5]);
    assert!(serde_json::from_value::<super::ShortcutRule>(rule).is_err());
}

