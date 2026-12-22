use std::collections::HashMap;

use crate::api::NotificationTarget;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Pending {
    sent: Option<bool>,
    wanted: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Confirmed {
    pub read: bool,
    pub send_next: Option<bool>,
}

#[derive(Debug, Default)]
pub struct Marks {
    pending: HashMap<NotificationTarget, Pending>,
    outran_a_load: HashMap<NotificationTarget, bool>,
}

impl Marks {
    pub fn wanted(&self) -> impl Iterator<Item = (&NotificationTarget, bool)> {
        self.pending
            .iter()
            .map(|(target, pending)| (target, pending.wanted))
    }

    pub fn want(&mut self, target: &NotificationTarget, read: bool) -> bool {
        if let Some(pending) = self.pending.get_mut(target) {
            pending.wanted = read;
            return false;
        }

        self.pending.insert(
            target.clone(),
            Pending {
                sent: Some(read),
                wanted: read,
            },
        );

        true
    }

    pub fn confirm(&mut self, target: &NotificationTarget, loading: bool) -> Option<Confirmed> {
        let Pending { sent, wanted } = *self.pending.get(target)?;
        let sent = sent?;
        self.pending.remove(target);

        if loading {
            self.outran_a_load.insert(target.clone(), sent);
        }

        let send_next = (wanted != sent).then_some(wanted);

        if let Some(next) = send_next {
            self.want(target, next);
        }

        Some(Confirmed {
            read: sent,
            send_next,
        })
    }

    pub fn fail(&mut self, target: &NotificationTarget) {
        self.pending.remove(target);
    }

    pub fn hold(&mut self, target: &NotificationTarget) {
        if let Some(pending) = self.pending.get_mut(target) {
            pending.sent = None;
        }
    }

    pub fn drop_held(&mut self) -> bool {
        let before = self.pending.len();
        self.pending.retain(|_, pending| pending.sent.is_some());

        self.pending.len() < before
    }

    pub fn outran_a_load(&self, target: &NotificationTarget) -> Option<bool> {
        self.outran_a_load.get(target).copied()
    }

    pub fn loads_finished(&mut self) {
        self.outran_a_load.clear();
    }

    pub fn resend(&mut self) -> Vec<(NotificationTarget, bool)> {
        self.pending
            .iter_mut()
            .map(|(target, pending)| {
                pending.sent = Some(pending.wanted);

                (target.clone(), pending.wanted)
            })
            .collect()
    }
}
