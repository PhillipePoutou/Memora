//! Fiches en blocs : seuls des appels aux cas d'usage. Une fiche ne se réécrit que par
//! ses blocs, jamais en texte simple.
use super::{Problem, Session};
use memora::{
    domain::{
        cycle::Target,
        print::Page,
        sheet::Sheet,
        subject::SubjectId,
        support::{Support, SupportId},
    },
    usecases::sheets::{self, Opened},
};

impl Session {
    pub fn open_sheet(&self, id: &SupportId) -> Result<Opened, Problem> {
        sheets::open(&self.store, self.owner()?, id)
    }

    pub fn create_sheet(
        &self,
        subject: &SubjectId,
        sheet: Sheet,
        links: &[Target],
    ) -> Result<Support, Problem> {
        sheets::create(&self.store, self.owner()?, subject, sheet, links)
    }

    /// `version` est celle de la fiche ouverte.
    pub fn save_sheet(
        &self,
        id: &SupportId,
        version: i64,
        sheet: Sheet,
    ) -> Result<Support, Problem> {
        sheets::save(&self.store, self.owner()?, id, version, sheet)
    }

    pub fn export_sheet(&self, id: &SupportId) -> Result<String, Problem> {
        sheets::export(&self.store, self.owner()?, id)
    }

    pub fn print_sheet(&self, id: &SupportId) -> Result<Page, Problem> {
        sheets::print(&self.store, self.owner()?, id)
    }
}
