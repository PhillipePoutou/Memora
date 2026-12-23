//! Archive portable d'un profil (MJ-BACKUP-001) : format et contrôles.
//!
//! Un seul fichier, sans compression. Il est en clair, ou entier dans une enveloppe
//! chiffrée ([`super::envelope`]) qui ne change rien à ce format. Il ne contient aucun nom de
//! fichier ni chemin : rien ne peut en sortir à la lecture.
//!
//! ```text
//! MEMORA-ARCHIVE 1
//! <SHA-256 de la ligne suivante, en hexadécimal>
//! <manifeste JSON : schéma, instant, et pour chaque table ses colonnes, son
//! nombre de lignes, sa taille et son SHA-256>
//! <une ligne JSON par enregistrement, table après table>
//! ```
//!
//! Le fichier s'écrit et se lit ligne à ligne : sa taille totale n'est pas bornée,
//! pour qu'un profil riche en images s'exporte toujours. Ce qui reste borné est
//! le nombre d'enregistrements, chaque image, et tout ce qui n'est pas une image.
//!
//! Les sommes de contrôle repèrent un fichier abîmé. Elles ne prouvent pas son
//! origine : le contenu reste une saisie non fiable, à valider après lecture.
use super::{envelope, profile::ProfileId};
use serde::de::{DeserializeSeed, Deserializer, Error, SeqAccess, Visitor};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::io::{self, BufRead, Read};

pub(crate) const MAGIC: &str = "MEMORA-ARCHIVE ";
/// Version du format de fichier. Le schéma des données est suivi à part.
const FORMAT: &str = "1";

/// Enregistrements d'une archive.
pub const MAX_ROWS: usize = 500_000;
/// Taille d'un enregistrement de [`PARTS`] ou de [`PAGES`] : une image ou un bloc
/// gardé à part, que l'application borne sous cette valeur.
pub const MAX_LINE: usize = 1024 * 1024;
/// Taille d'un enregistrement de texte, hors images. Aucun texte saisi à la
/// main ne l'approche.
pub const MAX_TEXT_LINE: usize = 16 * 1024 * 1024;
/// Taille de tous les enregistrements hors images.
pub const MAX_TEXT_BYTES: u64 = 256 * 1024 * 1024;
/// Table des images et blocs gardés à part (#48), jamais lue d'un bloc.
pub(crate) const PARTS: &str = "support_parts";
/// Table des pages de documents (#28), des images elles aussi.
const PAGES: &str = "document_pages";
const MAX_MANIFEST: usize = 64 * 1024;
/// Bornes de la forme, larges devant le schéma : sans elles, quelques octets par
/// valeur suffiraient à épuiser la mémoire avant tout contrôle des noms.
const MAX_TABLES: usize = 64;
const MAX_COLUMNS: usize = 16;
/// Plus grand entier que tout client sait relire sans le déformer.
const MAX_INTEGER: i64 = 1 << 53;

/// Pourquoi une archive n'est ni écrite ni restaurée. Aucun cas ne répète son
/// contenu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// Le fichier n'est pas une archive Memora.
    NotAnArchive,
    /// Format ou schéma plus récent, ou inconnu de cette version.
    UnknownVersion,
    TooLarge,
    /// Fichier tronqué, modifié ou mal formé.
    Corrupted,
    /// Données lisibles dont les valeurs ou les liens ne tiennent pas.
    Inconsistent,
    /// Sauvegarde chiffrée, à ouvrir d'abord avec sa phrase secrète.
    Locked,
    /// Le format ne distingue pas une phrase fausse d'une clé abîmée dans l'en-tête.
    WrongPassphrase,
    /// Fichier `age` d'une autre version, ou chiffré autrement que par une phrase.
    UnsupportedEncryption,
    /// La phrase demanderait trop de calcul et de mémoire à vérifier.
    TooCostly,
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::NotAnArchive => "ce fichier n'est pas une archive Memora",
            Self::UnknownVersion => "cette archive vient d'une version non prise en charge",
            Self::TooLarge => "l'archive est trop grande",
            Self::Corrupted => "l'archive est abîmée",
            Self::Inconsistent => "les données de l'archive sont incohérentes",
            Self::Locked => "cette sauvegarde est protégée par une phrase secrète",
            Self::WrongPassphrase => {
                "la phrase secrète est fausse, ou le début du fichier est abîmé"
            }
            Self::UnsupportedEncryption => {
                "ce fichier est chiffré d'une façon que Memora ne sait pas lire"
            }
            Self::TooCostly => "ouvrir ce fichier demanderait trop de calcul",
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cell {
    Null,
    Integer(i64),
    Text(String),
}

#[derive(Clone, PartialEq, Eq)]
pub struct Table {
    pub name: String,
    pub columns: Vec<String>,
    pub rows: Vec<Vec<Cell>>,
}

/// Contenu décodé, tout en mémoire : pour les petites archives et les essais.
/// L'application lit et écrit le fichier ligne à ligne. Sans `Debug` : il porte
/// toutes les données d'un élève.
#[derive(Clone, PartialEq, Eq)]
pub struct Archive {
    /// Schéma de la base qui l'a écrite.
    pub schema: i64,
    pub created_utc: i64,
    pub tables: Vec<Table>,
}

/// Les images à l'export.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pictures {
    /// Celles des fiches telles qu'elles sont aujourd'hui. Une image retirée
    /// d'une fiche n'est pas emportée.
    Included,
    /// Aucune : les fiches restaurées montrent une image absente.
    Omitted,
    /// Comme `Included`, avec en plus les documents (#28) : pages d'origine, zones et
    /// textes. Les deux autres choix ne les emportent pas, et l'écran doit le dire.
    WithDocuments,
}

/// Nombre et poids des images des fiches, hors images retirées, ou des documents.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PictureWeight {
    pub count: usize,
    /// Place qu'elles prennent dans l'archive.
    pub bytes: u64,
}

/// Ce qu'une archive contient, à montrer après l'avoir écrite ou avant de la
/// restaurer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Summary {
    pub profile_name: String,
    pub created_utc: i64,
    /// Taille de l'archive en clair. Chiffrée, elle pèse à peine plus.
    pub bytes: u64,
    pub subjects: usize,
    pub chapters: usize,
    pub courses: usize,
    pub cycles: usize,
    pub results: usize,
    pub exams: usize,
    pub supports: usize,
    /// Images que les fiches restaurées montreront.
    pub pictures: PictureWeight,
    /// Images des fiches restaurées que l'archive n'a pas.
    pub absent_pictures: usize,
    /// Documents restaurés, et place de leurs pages.
    pub documents: PictureWeight,
}

/// Profil de l'appareil qui ressemble à celui de l'archive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Duplicate {
    pub profile: ProfileId,
    pub name: String,
    pub same_name: bool,
    /// Objets de l'archive que ce profil possède déjà.
    pub shared: usize,
}

/// Résultat de la lecture d'une archive, avant toute écriture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preview {
    pub summary: Summary,
    pub duplicates: Vec<Duplicate>,
}

/// Ce qui porte un texte trop long pour la sauvegarde.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Item {
    Profile,
    Subject,
    Chapter,
    Course,
    Notion,
    Exam,
    Lesson,
    Deck,
    Card,
    Sheet,
    Other,
}

/// Élément dont un texte dépasse [`MAX_TEXT_LINE`], à montrer à l'élève.
#[derive(Clone, PartialEq, Eq)]
pub struct Oversized {
    pub item: Item,
    /// Début de son nom, titre ou recto, pour le retrouver. Peut être vide.
    pub label: String,
}

/// Le libellé est une saisie de l'élève : il reste hors des mises au point.
impl std::fmt::Debug for Oversized {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Oversized({:?})", self.item)
    }
}

impl std::fmt::Display for Oversized {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let name = match self.item {
            Item::Profile => "le profil",
            Item::Subject => "la matière",
            Item::Chapter => "le chapitre",
            Item::Course => "le cours",
            Item::Notion => "la notion",
            Item::Exam => "le contrôle",
            Item::Lesson => "le créneau",
            Item::Deck => "le paquet",
            Item::Card => "la carte",
            Item::Sheet => "la fiche",
            Item::Other => "un élément",
        };
        write!(f, "un texte trop long empêche la sauvegarde dans {name}")?;
        if !self.label.is_empty() {
            write!(f, " « {} »", self.label)?;
        }
        // Les anciennes rédactions sont gardées : raccourcir ne suffit pas.
        f.write_str(match self.item {
            Item::Card | Item::Sheet => " : recopiez-la en plus court, puis supprimez-la",
            Item::Subject | Item::Notion => " : raccourcissez-la",
            _ => " : raccourcissez-le",
        })
    }
}

/// Pourquoi un profil ne s'exporte pas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotExported {
    Refused(Refusal),
    TooLong(Oversized),
}

/// Que faire quand des profils ressemblent à celui de l'archive. Aucune fusion
/// n'existe : au mieux, la restauration ajoute un profil à côté.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnDuplicate {
    Refuse,
    /// À n'employer qu'après avoir montré les doublons à l'élève.
    KeepBoth,
}

fn hex(hash: Sha256) -> String {
    hash.finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn digest(bytes: &[u8]) -> String {
    hex(Sha256::new_with_prefix(bytes))
}

/// Table d'images, sans borne d'ensemble.
fn holds_pictures(table: &str) -> bool {
    matches!(table, PARTS | PAGES)
}

/// Plus longue ligne admise dans une table.
fn longest(table: &str) -> u64 {
    if holds_pictures(table) {
        MAX_LINE as u64
    } else {
        MAX_TEXT_LINE as u64
    }
}

/// Ligne d'un enregistrement de `table`, retour à la ligne compris.
pub(crate) fn record(table: &str, row: &[Cell]) -> Result<String, Refusal> {
    let values = row
        .iter()
        .map(|cell| match cell {
            Cell::Null => Ok(Value::Null),
            Cell::Integer(n) if n.unsigned_abs() > MAX_INTEGER as u64 => Err(Refusal::Inconsistent),
            Cell::Integer(n) => Ok(Value::from(*n)),
            Cell::Text(text) => Ok(Value::from(text.as_str())),
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mut line = Value::Array(values).to_string();
    if line.len() as u64 > longest(table) {
        return Err(Refusal::TooLarge);
    }
    line.push('\n');
    Ok(line)
}

/// Ce que le manifeste dit d'une table, compté avant d'écrire ses lignes.
pub(crate) struct Tally {
    name: String,
    columns: Vec<String>,
    rows: usize,
    bytes: u64,
    hash: Sha256,
}

impl Tally {
    pub(crate) fn new(name: &str, columns: Vec<String>) -> Self {
        Self {
            name: name.to_owned(),
            columns,
            rows: 0,
            bytes: 0,
            hash: Sha256::new(),
        }
    }

    pub(crate) fn add(&mut self, line: &str) {
        self.rows += 1;
        self.bytes += line.len() as u64;
        self.hash.update(line.as_bytes());
    }
}

/// Début de l'archive, jusqu'à la première ligne de données.
pub(crate) fn header(
    schema: i64,
    created_utc: i64,
    tables: Vec<Tally>,
) -> Result<Vec<u8>, Refusal> {
    bounded(tables.iter().map(|t| (t.name.as_str(), t.rows, t.bytes)))?;
    let sections: Vec<Value> = tables
        .into_iter()
        .map(|table| {
            json!({
                "name": table.name,
                "columns": table.columns,
                "rows": table.rows,
                "bytes": table.bytes,
                "sha256": hex(table.hash),
            })
        })
        .collect();
    let manifest = json!({
        "schema": schema,
        "created_utc": created_utc,
        "tables": sections,
    })
    .to_string();
    Ok(format!(
        "{MAGIC}{FORMAT}\n{}\n{manifest}\n",
        digest(manifest.as_bytes())
    )
    .into_bytes())
}

/// Bornes sur l'ensemble des tables, dites par leur nom, lignes et octets.
fn bounded<'a>(tables: impl Iterator<Item = (&'a str, usize, u64)>) -> Result<(), Refusal> {
    let (mut rows, mut text) = (0usize, 0u64);
    for (name, count, bytes) in tables {
        rows = rows.saturating_add(count);
        if !holds_pictures(name) {
            text = text.saturating_add(bytes);
        }
    }
    if rows > MAX_ROWS || text > MAX_TEXT_BYTES {
        return Err(Refusal::TooLarge);
    }
    Ok(())
}

/// Lecture interrompue : l'archive est refusée, ou le fichier ne se lit plus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Broken {
    Refused(Refusal),
    File(io::ErrorKind),
}

impl From<Refusal> for Broken {
    fn from(refusal: Refusal) -> Self {
        Self::Refused(refusal)
    }
}

impl From<io::Error> for Broken {
    fn from(error: io::Error) -> Self {
        match error.kind() {
            // Un fichier ne répond jamais ainsi : c'est le déchiffrement, qui n'a pas
            // reconnu un morceau ou n'a pas trouvé le dernier.
            io::ErrorKind::InvalidData | io::ErrorKind::UnexpectedEof => {
                Self::Refused(Refusal::Corrupted)
            }
            kind => Self::File(kind),
        }
    }
}

/// Table annoncée par le manifeste.
#[derive(PartialEq, Eq)]
pub(crate) struct Head {
    pub(crate) name: String,
    pub(crate) columns: Vec<String>,
    pub(crate) rows: usize,
    bytes: u64,
    sha256: String,
}

#[derive(PartialEq, Eq)]
pub(crate) struct Manifest {
    pub(crate) schema: i64,
    pub(crate) created_utc: i64,
    pub(crate) tables: Vec<Head>,
}

/// Ligne suivante, sans son retour, de `limit` octets au plus.
fn line(input: &mut impl BufRead, limit: usize) -> Result<Vec<u8>, Broken> {
    let mut line = Vec::new();
    input
        .by_ref()
        .take(limit as u64 + 1)
        .read_until(b'\n', &mut line)?;
    if line.last() == Some(&b'\n') {
        line.pop();
        Ok(line)
    } else if line.len() > limit {
        Err(Refusal::TooLarge.into())
    } else {
        Err(Refusal::Corrupted.into())
    }
}

/// Vérifie le format et les bornes annoncées. Ni les noms de tables ni les liens
/// ne sont jugés ici : la base le fait à la restauration.
pub(crate) fn manifest(input: &mut impl BufRead) -> Result<Manifest, Broken> {
    let mut magic = Vec::new();
    input
        .by_ref()
        .take(MAGIC.len() as u64)
        .read_to_end(&mut magic)?;
    if magic.len() == MAGIC.len() && envelope::MAGIC.as_bytes().starts_with(&magic) {
        return Err(Refusal::Locked.into());
    }
    if magic != MAGIC.as_bytes() {
        return Err(Refusal::NotAnArchive.into());
    }
    if line(input, 16)? != FORMAT.as_bytes() {
        return Err(Refusal::UnknownVersion.into());
    }
    let checksum = line(input, 64)?;
    let manifest = line(input, MAX_MANIFEST)?;
    if checksum != digest(&manifest).as_bytes() {
        return Err(Refusal::Corrupted.into());
    }
    let manifest: Value = serde_json::from_slice(&manifest).map_err(|_| Refusal::Corrupted)?;
    let number = |value: &Value, key: &str| value[key].as_i64().ok_or(Refusal::Corrupted);
    let size = |value: &Value, key: &str| value[key].as_u64().ok_or(Refusal::Corrupted);
    let schema = number(&manifest, "schema")?;
    let created_utc = number(&manifest, "created_utc")?;
    let sections = manifest["tables"].as_array().ok_or(Refusal::Corrupted)?;
    if sections.len() > MAX_TABLES {
        return Err(Refusal::TooLarge.into());
    }
    let mut tables = Vec::new();
    for section in sections {
        let name = section["name"].as_str().ok_or(Refusal::Corrupted)?;
        let columns = section["columns"].as_array().ok_or(Refusal::Corrupted)?;
        if columns.len() > MAX_COLUMNS {
            return Err(Refusal::TooLarge.into());
        }
        let columns = columns
            .iter()
            .map(|c| c.as_str().map(str::to_owned).ok_or(Refusal::Corrupted))
            .collect::<Result<_, _>>()?;
        tables.push(Head {
            name: name.to_owned(),
            columns,
            rows: usize::try_from(size(section, "rows")?).map_err(|_| Refusal::Corrupted)?,
            bytes: size(section, "bytes")?,
            sha256: section["sha256"]
                .as_str()
                .ok_or(Refusal::Corrupted)?
                .to_owned(),
        });
    }
    bounded(tables.iter().map(|t| (t.name.as_str(), t.rows, t.bytes)))?;
    Ok(Manifest {
        schema,
        created_utc,
        tables,
    })
}

/// Lit les lignes d'une table, une à une, et vérifie son nombre et sa somme à la
/// fin : ce que `each` en a fait ne vaut qu'après un retour sans erreur.
pub(crate) fn section<E: From<Broken>>(
    input: &mut impl BufRead,
    head: &Head,
    mut each: impl FnMut(Vec<Cell>) -> Result<(), E>,
) -> Result<(), E> {
    let mut hash = Sha256::new();
    let (mut left, mut count) = (head.bytes, 0);
    while left > 0 {
        let longest = longest(&head.name);
        let limit = left.min(longest + 1) - 1;
        let record = line(input, limit as usize).map_err(|broken| {
            // Une ligne qui dépasse sa table n'est pas pour autant trop grande.
            match broken {
                Broken::Refused(Refusal::TooLarge) if limit < longest => Refusal::Corrupted.into(),
                other => other,
            }
        })?;
        left -= record.len() as u64 + 1;
        hash.update(&record);
        hash.update(b"\n");
        if count == head.rows {
            return Err(Broken::from(Refusal::Corrupted).into());
        }
        count += 1;
        each(row(&record, head.columns.len()).map_err(Broken::from)?)?;
    }
    if count != head.rows || hex(hash) != head.sha256 {
        return Err(Broken::from(Refusal::Corrupted).into());
    }
    Ok(())
}

/// Rien ne suit la dernière table.
pub(crate) fn end(input: &mut impl BufRead) -> Result<(), Broken> {
    if input.fill_buf()?.is_empty() {
        Ok(())
    } else {
        Err(Refusal::Corrupted.into())
    }
}

impl Archive {
    pub fn encode(&self) -> Result<Vec<u8>, Refusal> {
        let mut body = Vec::new();
        let mut tallies = Vec::new();
        for table in &self.tables {
            let mut tally = Tally::new(&table.name, table.columns.clone());
            for row in &table.rows {
                let line = record(&table.name, row)?;
                tally.add(&line);
                body.extend_from_slice(line.as_bytes());
            }
            tallies.push(tally);
        }
        let mut bytes = header(self.schema, self.created_utc, tallies)?;
        bytes.append(&mut body);
        Ok(bytes)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, Refusal> {
        Self::read(bytes).map_err(|broken| match broken {
            Broken::Refused(refusal) => refusal,
            // Une tranche en mémoire se lit toujours.
            Broken::File(_) => Refusal::Corrupted,
        })
    }

    fn read(mut input: &[u8]) -> Result<Self, Broken> {
        let manifest = manifest(&mut input)?;
        let mut tables = Vec::new();
        for head in manifest.tables {
            let mut rows = Vec::new();
            section(&mut input, &head, |row| {
                rows.push(row);
                Ok::<_, Broken>(())
            })?;
            tables.push(Table {
                name: head.name,
                columns: head.columns,
                rows,
            });
        }
        end(&mut input)?;
        Ok(Self {
            schema: manifest.schema,
            created_utc: manifest.created_utc,
            tables,
        })
    }
}

/// Une ligne est reçue d'ailleurs : ses valeurs se lisent une à une, et rien n'est
/// construit de ce qui n'est pas admis.
fn row(record: &[u8], width: usize) -> Result<Vec<Cell>, Refusal> {
    let mut input = serde_json::Deserializer::from_slice(record);
    let cells = Row(width)
        .deserialize(&mut input)
        .map_err(|_| Refusal::Corrupted)?;
    input.end().map_err(|_| Refusal::Corrupted)?;
    Ok(cells)
}

/// Liste d'exactement ce nombre de valeurs.
struct Row(usize);

impl<'de> DeserializeSeed<'de> for Row {
    type Value = Vec<Cell>;

    fn deserialize<D: Deserializer<'de>>(self, input: D) -> Result<Self::Value, D::Error> {
        input.deserialize_seq(self)
    }
}

impl<'de> Visitor<'de> for Row {
    type Value = Vec<Cell>;

    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} valeurs", self.0)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut values: A) -> Result<Self::Value, A::Error> {
        let mut cells = Vec::with_capacity(self.0);
        while cells.len() < self.0 {
            match values.next_element_seed(Scalar)? {
                Some(cell) => cells.push(cell),
                None => return Err(A::Error::custom("valeur manquante")),
            }
        }
        // Une valeur de trop arrête la lecture sans être lue.
        values.next_element_seed(Excess)?;
        Ok(cells)
    }
}

struct Excess;

impl<'de> DeserializeSeed<'de> for Excess {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, _: D) -> Result<(), D::Error> {
        Err(D::Error::custom("valeur de trop"))
    }
}

/// `null`, entier ou texte. Une liste, un objet, un booléen ou un décimal est
/// refusé dès son début.
struct Scalar;

impl<'de> DeserializeSeed<'de> for Scalar {
    type Value = Cell;

    fn deserialize<D: Deserializer<'de>>(self, input: D) -> Result<Cell, D::Error> {
        input.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Scalar {
    type Value = Cell;

    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("null, un entier ou un texte")
    }

    fn visit_unit<E: Error>(self) -> Result<Cell, E> {
        Ok(Cell::Null)
    }

    fn visit_i64<E: Error>(self, n: i64) -> Result<Cell, E> {
        if n.unsigned_abs() > MAX_INTEGER as u64 {
            return Err(E::custom("entier trop grand"));
        }
        Ok(Cell::Integer(n))
    }

    fn visit_u64<E: Error>(self, n: u64) -> Result<Cell, E> {
        self.visit_i64(i64::try_from(n).map_err(|_| E::custom("entier trop grand"))?)
    }

    fn visit_str<E: Error>(self, text: &str) -> Result<Cell, E> {
        Ok(Cell::Text(text.to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Archive {
        Archive {
            schema: 13,
            created_utc: 1,
            tables: vec![Table {
                name: "t".into(),
                columns: vec!["a".into(), "b".into(), "c".into()],
                rows: vec![vec![
                    Cell::Null,
                    Cell::Integer(-2),
                    Cell::Text("é\n\"".into()),
                ]],
            }],
        }
    }

    #[test]
    fn reads_back_what_it_writes() {
        let bytes = sample().encode().unwrap();
        assert!(Archive::decode(&bytes) == Ok(sample()));
    }

    #[test]
    fn any_truncation_or_changed_byte_is_refused() {
        let bytes = sample().encode().unwrap();
        for length in 0..bytes.len() {
            assert!(Archive::decode(&bytes[..length]).is_err(), "{length}");
        }
        for position in 0..bytes.len() {
            let mut damaged = bytes.clone();
            damaged[position] ^= 1;
            assert!(Archive::decode(&damaged).is_err(), "{position}");
        }
        let mut longer = bytes;
        longer.push(b'\n');
        assert!(Archive::decode(&longer) == Err(Refusal::Corrupted));
    }

    #[test]
    fn names_the_reason() {
        let refused = |bytes: &[u8]| Archive::decode(bytes).err().unwrap();
        assert_eq!(refused(b"PK\x03\x04"), Refusal::NotAnArchive);
        assert_eq!(refused(b"MEMORA-ARCHIVE 2\n"), Refusal::UnknownVersion);
        let endless = [b"MEMORA-ARCHIVE ".as_slice(), &[b'1'; 64]].concat();
        assert_eq!(refused(&endless), Refusal::TooLarge);
    }

    /// Seules les images échappent à la borne de taille d'ensemble.
    #[test]
    fn bounds_all_text_but_not_the_pictures() {
        let announced = |name: &str| {
            let manifest = format!(
                r#"{{"schema":13,"created_utc":1,"tables":[{{"name":"{name}","columns":[],"rows":1,"bytes":{},"sha256":""}}]}}"#,
                MAX_TEXT_BYTES + 1
            );
            let bytes = format!("{MAGIC}1\n{}\n{manifest}\n", digest(manifest.as_bytes()));
            Archive::decode(bytes.as_bytes()).err()
        };
        assert_eq!(announced("t"), Some(Refusal::TooLarge));
        // Annonce admise, mais rien ne suit.
        assert_eq!(announced(PARTS), Some(Refusal::Corrupted));
    }

    #[test]
    fn bounds_the_shape_before_reading_any_record() {
        let mut wide = sample();
        wide.tables[0].columns = vec![String::new(); MAX_COLUMNS + 1];
        wide.tables[0].rows = vec![vec![Cell::Integer(0); MAX_COLUMNS + 1]];
        assert!(Archive::decode(&wide.encode().unwrap()) == Err(Refusal::TooLarge));
        let mut many = sample();
        many.tables = vec![many.tables[0].clone(); MAX_TABLES + 1];
        assert!(Archive::decode(&many.encode().unwrap()) == Err(Refusal::TooLarge));
    }

    #[test]
    fn bounds_each_record_and_the_announced_count() {
        // Un texte dépasse la borne d'une image, pas une image la sienne.
        let mut long = sample();
        long.tables[0].rows[0][2] = Cell::Text("x".repeat(2 * MAX_LINE));
        assert!(Archive::decode(&long.encode().unwrap()) == Ok(long));
        let mut huge = sample();
        huge.tables[0].name = PARTS.into();
        huge.tables[0].rows[0][2] = Cell::Text("x".repeat(MAX_LINE));
        assert_eq!(huge.encode(), Err(Refusal::TooLarge));
        // Manifeste cohérent avec sa somme, mais qui annonce trop de lignes.
        let manifest = format!(
            r#"{{"schema":13,"created_utc":1,"tables":[{{"name":"t","columns":[],"rows":{},"bytes":0,"sha256":""}}]}}"#,
            MAX_ROWS + 1
        );
        let bytes = format!("{MAGIC}1\n{}\n{manifest}\n", digest(manifest.as_bytes()));
        assert!(Archive::decode(bytes.as_bytes()) == Err(Refusal::TooLarge));
    }

    /// Une table annonce plus qu'elle ne porte, ou une ligne dépasse la borne.
    #[test]
    fn bounds_each_line_of_a_table_as_it_is_read() {
        let mut text = sample();
        text.tables[0].rows[0][2] = Cell::Text("x".repeat(MAX_TEXT_LINE));
        assert_eq!(text.encode(), Err(Refusal::TooLarge));
        let refused = |bytes: usize, body: &[u8]| {
            let manifest = format!(
                r#"{{"schema":13,"created_utc":1,"tables":[{{"name":"{PARTS}","columns":[],"rows":1,"bytes":{bytes},"sha256":""}}]}}"#
            );
            let head = format!("{MAGIC}1\n{}\n{manifest}\n", digest(manifest.as_bytes()));
            Archive::decode(&[head.as_bytes(), body].concat()).err()
        };
        let endless = vec![b'x'; MAX_LINE + 2];
        assert_eq!(refused(usize::MAX, &endless), Some(Refusal::TooLarge));
        assert_eq!(refused(3, &endless), Some(Refusal::Corrupted));
        assert_eq!(refused(usize::MAX, b"[]\n"), Some(Refusal::Corrupted));
    }

    #[test]
    fn a_line_holds_only_the_expected_simple_values() {
        assert_eq!(
            row(br#"[null,-2,"a"]"#, 3),
            Ok(vec![Cell::Null, Cell::Integer(-2), Cell::Text("a".into())])
        );
        let refused: [&[u8]; 9] = [
            br#"[null,-2,"a",0]"#,
            br#"[null,-2]"#,
            br#"[null,-2,["a"]]"#,
            br#"[null,-2,{"a":0}]"#,
            br#"[null,-2,true]"#,
            br#"[null,-2,1.5]"#,
            br#"[null,-2,9007199254740993]"#,
            br#"[null,-2,"a"]0"#,
            br#"{"a":0}"#,
        ];
        for line in refused {
            assert_eq!(row(line, 3), Err(Refusal::Corrupted), "{line:?}");
        }
        // La lecture s'arrête à la première valeur de trop, sans lire la suite.
        let unfinished = br#"[0,[[[[[[["#;
        assert_eq!(row(unfinished, 1), Err(Refusal::Corrupted));
    }
}
