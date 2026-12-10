//! A menu preview carries text fragments only. Allocate numbers on explicit
//! copy, in the same disk transaction as normal counters. Retry is idempotent.
use super::*;

#[derive(Default)]
pub(super) struct Slots {
    markers: Vec<String>,
    names: Vec<String>,
}
impl Slots {
    pub fn push(&mut self, name: &str) -> String {
        let marker = random_uuid_v4();
        self.markers.push(marker.clone());
        self.names.push(name.to_owned());
        marker
    }
    pub fn finish(self, text: &str) -> Option<(Display, Option<Ticket>)> {
        let mut tail = text;
        let mut parts = Vec::new();
        for marker in self.markers {
            let (before, after) = tail.split_once(&marker)?;
            parts.push(before.to_owned());
            tail = after;
        }
        parts.push(tail.to_owned());
        let ticket = (!self.names.is_empty()).then(|| Ticket {
            id: random_uuid_v4(),
            names: self.names,
            numbers: None,
        });
        Some((
            Display {
                parts,
                id: ticket.as_ref().map(|t| t.id.clone()),
            },
            ticket,
        ))
    }
}
#[derive(Clone, Serialize)]
pub(super) struct Display {
    parts: Vec<String>,
    id: Option<String>,
}
#[derive(Clone)]
pub(super) struct Ticket {
    id: String,
    names: Vec<String>,
    numbers: Option<Vec<String>>,
}
impl Ticket {
    fn claim(
        &mut self,
        id: &str,
        counters: &mut HashMap<String, u64>,
        save: impl FnOnce(&HashMap<String, u64>) -> Result<(), String>,
    ) -> Result<Vec<String>, String> {
        if self.id != id {
            return Err("Откройте фразу заново.".into());
        }
        if let Some(ref numbers) = self.numbers {
            return Ok(numbers.clone());
        }
        let mut next = counters.clone();
        let mut numbers = Vec::new();
        for name in &self.names {
            let value = next.entry(name.clone()).or_default();
            *value = value.checked_add(1).ok_or("Переполнение счётчика")?;
            numbers.push(value.to_string());
        }
        save(&next)?;
        *counters = next;
        self.numbers = Some(numbers.clone());
        Ok(numbers)
    }
}
#[tauri::command]
pub fn claim_preview(app: AppHandle, id: String) -> Result<Vec<String>, String> {
    let gate = app.state::<persistence::Gate>();
    let mut disk = gate.lock().map_err(|_| "Хранилище недоступно")?;
    disk.writable()?;
    let state = app.state::<AppState>();
    // Serialize all counter changes with the disk gate. Never hold the
    // keyboard listener's state lock during a filesystem write.
    let (mut ticket, mut counters) = {
        let s = state.lock().map_err(|_| "База недоступна")?;
        (
            s.preview_ticket.clone().ok_or("Откройте фразу заново.")?,
            s.counters.clone(),
        )
    };
    let numbers = ticket.claim(&id, &mut counters, |next| {
        disk.commit(&[(storage::COUNTERS, storage::encode(next)?)])
    })?;
    let mut s = state.lock().map_err(|_| "База недоступна")?;
    s.counters = counters;
    if s.preview_ticket.as_ref().is_some_and(|t| t.id == id) {
        s.preview_ticket = Some(ticket)
    }
    Ok(numbers)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preview_defers_numbers_and_preserves_every_other_value() {
        let mut vars = HashMap::new();
        vars.insert("v".into(), "{{counter:a}}".into());
        let mut ctx = ExpandCtx::preview(
            HashMap::new(),
            "literal {{counter}}".into(),
            vars,
            HashMap::new(),
        );
        ctx.slots = Some(Slots::default());
        let (text, _) = expand_template(
            "{{v}} / {{counter:a}} / {{clipboard}} / {{counter}}",
            &mut ctx,
        );
        let (display, ticket) = ctx.slots.take().unwrap().finish(&text).unwrap();
        assert_eq!(display.parts, ["", " / ", " / literal {{counter}} / ", ""]);
        let mut t = ticket.unwrap();
        let id = t.id.clone();
        let mut counters = HashMap::from([("a".to_string(), 8)]);
        assert!(t.claim("stale", &mut counters, |_| panic!()).is_err());
        assert!(t.claim(&id, &mut counters, |_| Err("disk".into())).is_err());
        assert_eq!(counters["a"], 8);
        counters.insert("a".into(), 9);
        assert_eq!(
            t.claim(&id, &mut counters, |_| Ok(())).unwrap(),
            ["10", "11", "1"]
        );
        assert_eq!(
            t.claim(&id, &mut counters, |_| panic!()).unwrap(),
            ["10", "11", "1"]
        );
        assert_eq!(counters["a"], 11);
    }
    #[test]
    fn overflow_and_plain_preview_do_not_write() {
        let (_, t) = Slots::default().finish("ok").unwrap();
        assert!(t.is_none());
        let mut slots = Slots::default();
        let marker = slots.push("n");
        let (_, t) = slots.finish(&marker).unwrap();
        let mut t = t.unwrap();
        let id = t.id.clone();
        let mut c = HashMap::from([("n".into(), u64::MAX)]);
        assert!(t.claim(&id, &mut c, |_| panic!()).is_err());
        assert_eq!(c["n"], u64::MAX);
    }
}
