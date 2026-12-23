use super::{ApiCommand, ImageCommand, PlatformCommand, RuntimeCommand, StoreCommand};
use crate::github::PullAddress;
use crate::store::Account;

#[derive(Debug, Clone)]
pub enum Effect {
    Api(ApiCommand),
    Store(StoreCommand),
    Platform(PlatformCommand),
    Image(ImageCommand),
    LoadPullRequest(PullAddress),
    CheckAccount(Box<Account>),
}

#[derive(Debug, Clone, Default)]
pub struct Effects(Vec<Effect>);

impl Effects {
    pub fn one(effect: Effect) -> Self {
        Effects(vec![effect])
    }

    pub fn when(condition: bool, effect: Effect) -> Self {
        if condition {
            Effects::one(effect)
        } else {
            Effects::default()
        }
    }

    pub fn push(&mut self, effect: Effect) {
        self.0.push(effect);
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn iter(&self) -> std::slice::Iter<'_, Effect> {
        self.0.iter()
    }

    pub fn or_else(self, other: impl FnOnce() -> Effects) -> Effects {
        if self.0.is_empty() {
            other()
        } else {
            self
        }
    }
}

impl From<Effect> for Effects {
    fn from(effect: Effect) -> Self {
        Effects::one(effect)
    }
}

impl From<Option<Effect>> for Effects {
    fn from(effect: Option<Effect>) -> Self {
        match effect {
            Some(effect) => Effects::one(effect),
            None => Effects::default(),
        }
    }
}

impl IntoIterator for Effects {
    type Item = Effect;
    type IntoIter = std::vec::IntoIter<Effect>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl Extend<Effect> for Effects {
    fn extend<T: IntoIterator<Item = Effect>>(&mut self, effects: T) {
        self.0.extend(effects);
    }
}

impl FromIterator<Effect> for Effects {
    fn from_iter<T: IntoIterator<Item = Effect>>(effects: T) -> Self {
        Effects(effects.into_iter().collect())
    }
}

#[derive(Debug, Clone)]
pub enum Commands {
    Effects(Effects),
    Runtime(RuntimeCommand),
}

impl Default for Commands {
    fn default() -> Self {
        Commands::Effects(Effects::default())
    }
}

impl Commands {
    pub fn runtime(command: RuntimeCommand) -> Self {
        Commands::Runtime(command)
    }

    pub fn is_empty(&self) -> bool {
        match self {
            Commands::Effects(effects) => effects.is_empty(),
            Commands::Runtime(_) => false,
        }
    }
}

impl From<Effects> for Commands {
    fn from(effects: Effects) -> Self {
        Commands::Effects(effects)
    }
}

impl From<Effect> for Commands {
    fn from(effect: Effect) -> Self {
        Commands::Effects(Effects::one(effect))
    }
}
