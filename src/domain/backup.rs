//! Archive portable d'un profil (MJ-BACKUP-001) : format et contrôles.
//!
//! Un seul fichier, sans compression ni chiffrement. Il ne contient aucun nom de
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
//! Les sommes de contrôle repèrent un fichier abîmé. Elles ne prouvent pas son
//! origine : le contenu reste une saisie non fiable, à valider après lecture.
use super::profile::ProfileId;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const MAGIC: &str = "MEMORA-ARCHIVE ";
/// Version du format de fichier. Le schéma des données est suivi à part.
const FORMAT: &str = "1";

/// Taille d'une archive, à l'écriture comme à la lecture.
pub const MAX_BYTES: usize = 64 * 1024 * 1024;
/// Enregistrements d'une archive.
pub const MAX_ROWS: usize = 500_000;
/// Taille d'un enregistrement, donc d'un texte saisi.
pub const MAX_LINE: usize = 1024 * 1024;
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
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::NotAnArchive => "ce fichier n'est pas une archive Memora",
            Self::UnknownVersion => "cette archive vient d'une version non prise en charge",
            Self::TooLarge => "l'archive est trop grande",
            Self::Corrupted => "l'archive est abîmée",
            Self::Inconsistent => "les données de l'archive sont incohérentes",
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

/// Contenu décodé. Sans `Debug` : il porte toutes les données d'un élève.
#[derive(Clone, PartialEq, Eq)]
pub struct Archive {
    /// Schéma de la base qui l'a écrite.
    pub schema: i64,
    pub created_utc: i64,
    pub tables: Vec<Table>,
}

/// Ce qu'une archive contient, à montrer avant de l'écrire ou de la restaurer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Summary {
    pub profile_name: String,
    pub created_utc: i64,
    pub bytes: usize,
    pub subjects: usize,
    pub chapters: usize,
    pub courses: usize,
    pub cycles: usize,
    pub results: usize,
    pub exams: usize,
    pub supports: usize,
}

/// Archive prête à écrire, après l'avertissement à l'élève.
#[derive(Clone, PartialEq, Eq)]
pub struct Export {
    pub summary: Summary,
    pub bytes: Vec<u8>,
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

/// Que faire quand des profils ressemblent à celui de l'archive. Aucune fusion
/// n'existe : au mieux, la restauration ajoute un profil à côté.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnDuplicate {
    Refuse,
    /// À n'employer qu'après avoir montré les doublons à l'élève.
    KeepBoth,
}

fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

impl Archive {
    pub fn encode(&self) -> Result<Vec<u8>, Refusal> {
        let mut body = Vec::new();
        let mut sections = Vec::new();
        let mut total = 0;
        for table in &self.tables {
            let start = body.len();
            for row in &table.rows {
                let values: Vec<Value> = row
                    .iter()
                    .map(|cell| match cell {
                        Cell::Null => Value::Null,
                        Cell::Integer(n) => Value::from(*n),
                        Cell::Text(text) => Value::from(text.as_str()),
                    })
                    .collect();
                if row
                    .iter()
                    .any(|c| matches!(c, Cell::Integer(n) if n.unsigned_abs() > MAX_INTEGER as u64))
                {
                    return Err(Refusal::Inconsistent);
                }
                let line = Value::Array(values).to_string();
                if line.len() > MAX_LINE || body.len() + line.len() >= MAX_BYTES {
                    return Err(Refusal::TooLarge);
                }
                body.extend_from_slice(line.as_bytes());
                body.push(b'\n');
            }
            total += table.rows.len();
            sections.push(json!({
                "name": table.name,
                "columns": table.columns,
                "rows": table.rows.len(),
                "bytes": body.len() - start,
                "sha256": digest(&body[start..]),
            }));
        }
        let manifest = json!({
            "schema": self.schema,
            "created_utc": self.created_utc,
            "tables": sections,
        })
        .to_string();
        let mut bytes = format!(
            "{MAGIC}{FORMAT}\n{}\n{manifest}\n",
            digest(manifest.as_bytes())
        )
        .into_bytes();
        if total > MAX_ROWS || bytes.len() + body.len() > MAX_BYTES {
            return Err(Refusal::TooLarge);
        }
        bytes.append(&mut body);
        Ok(bytes)
    }

    /// Vérifie tailles, format et sommes de contrôle. Ni les noms de tables ni
    /// les liens ne sont jugés ici : la base le fait à la restauration.
    pub fn decode(bytes: &[u8]) -> Result<Self, Refusal> {
        if bytes.len() > MAX_BYTES {
            return Err(Refusal::TooLarge);
        }
        let rest = bytes
            .strip_prefix(MAGIC.as_bytes())
            .ok_or(Refusal::NotAnArchive)?;
        let (format, rest) = line(rest, 16)?;
        if format != FORMAT.as_bytes() {
            return Err(Refusal::UnknownVersion);
        }
        let (checksum, rest) = line(rest, 64)?;
        let (manifest, mut body) = line(rest, MAX_MANIFEST)?;
        if checksum != digest(manifest).as_bytes() {
            return Err(Refusal::Corrupted);
        }
        let manifest: Value = serde_json::from_slice(manifest).map_err(|_| Refusal::Corrupted)?;
        let number = |value: &Value, key: &str| value[key].as_i64().ok_or(Refusal::Corrupted);
        let size = |value: &Value, key: &str| {
            usize::try_from(number(value, key)?).map_err(|_| Refusal::Corrupted)
        };
        let schema = number(&manifest, "schema")?;
        let created_utc = number(&manifest, "created_utc")?;
        let sections = manifest["tables"].as_array().ok_or(Refusal::Corrupted)?;
        if sections.len() > MAX_TABLES {
            return Err(Refusal::TooLarge);
        }
        let mut tables = Vec::new();
        let mut total = 0usize;
        for section in sections {
            let name = section["name"].as_str().ok_or(Refusal::Corrupted)?;
            let columns = section["columns"].as_array().ok_or(Refusal::Corrupted)?;
            if columns.len() > MAX_COLUMNS {
                return Err(Refusal::TooLarge);
            }
            let columns: Vec<String> = columns
                .iter()
                .map(|c| c.as_str().map(str::to_owned).ok_or(Refusal::Corrupted))
                .collect::<Result<_, _>>()?;
            let count = size(section, "rows")?;
            total = total.saturating_add(count);
            if total > MAX_ROWS {
                return Err(Refusal::TooLarge);
            }
            let (mut data, after) = body
                .split_at_checked(size(section, "bytes")?)
                .ok_or(Refusal::Corrupted)?;
            body = after;
            if section["sha256"].as_str() != Some(&digest(data)) {
                return Err(Refusal::Corrupted);
            }
            let mut rows = Vec::new();
            while !data.is_empty() {
                let (record, after) = line(data, MAX_LINE)?;
                data = after;
                if rows.len() == count {
                    return Err(Refusal::Corrupted);
                }
                rows.push(row(record, columns.len())?);
            }
            if rows.len() != count {
                return Err(Refusal::Corrupted);
            }
            tables.push(Table {
                name: name.to_owned(),
                columns,
                rows,
            });
        }
        if !body.is_empty() {
            return Err(Refusal::Corrupted);
        }
        Ok(Self {
            schema,
            created_utc,
            tables,
        })
    }
}

/// Première ligne, de `limit` octets au plus, et la suite.
fn line(bytes: &[u8], limit: usize) -> Result<(&[u8], &[u8]), Refusal> {
    let window = &bytes[..bytes.len().min(limit + 1)];
    match window.iter().position(|b| *b == b'\n') {
        Some(end) => Ok((&bytes[..end], &bytes[end + 1..])),
        None if bytes.len() > limit => Err(Refusal::TooLarge),
        None => Err(Refusal::Corrupted),
    }
}

fn row(record: &[u8], width: usize) -> Result<Vec<Cell>, Refusal> {
    let values: Vec<Value> = serde_json::from_slice(record).map_err(|_| Refusal::Corrupted)?;
    if values.len() != width {
        return Err(Refusal::Corrupted);
    }
    values
        .into_iter()
        .map(|value| match value {
            Value::Null => Ok(Cell::Null),
            Value::String(text) => Ok(Cell::Text(text)),
            Value::Number(n) => n
                .as_i64()
                .filter(|n| n.unsigned_abs() <= MAX_INTEGER as u64)
                .map(Cell::Integer)
                .ok_or(Refusal::Corrupted),
            _ => Err(Refusal::Corrupted),
        })
        .collect()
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
        assert_eq!(refused(&vec![0; MAX_BYTES + 1]), Refusal::TooLarge);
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
        let mut huge = sample();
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
}
