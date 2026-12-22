//! Cas d'usage indépendants de GPUI.
pub mod school;
pub mod storage;

#[derive(Debug, PartialEq)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub version: i64,
    pub created_utc: i64,
}

pub trait Profiles {
    type Error;
    fn insert(&self, name: &str) -> Result<Profile, Self::Error>;
    fn load(&self, id: &str) -> Result<Option<Profile>, Self::Error>;
}

pub fn create_profile<S: Profiles>(store: &S, name: &str) -> Result<Option<Profile>, S::Error> {
    let name = name.trim();
    if name.is_empty() {
        return Ok(None);
    }
    store.insert(name).map(Some)
}
