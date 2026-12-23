//! Fiche mémo en blocs, indépendante du client. Format décrit dans
//! docs/format-fiche.md.
//!
//! Le titre et le texte d'une fiche restent ceux des supports (#25) : [`plain`] en
//! tire la version sans mise en forme.
//!
//! [`plain`]: Sheet::plain
pub use super::picture::{MAX_IMAGE_BYTES, MAX_SIDE, Picture};
use super::{profile::Invalid, subject::spaced};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde::de::{
    DeserializeSeed, Deserializer, Error as _, IgnoredAny, MapAccess, SeqAccess, Visitor,
};
use serde_json::{Map, Value, json, value::RawValue};
use std::collections::BTreeMap;

const FORMAT: &str = "memora.fiche";
const VERSION: u64 = 1;
/// Version écrite, et la plus récente lue, de chaque bloc connu. Tout ajout à un
/// bloc augmente la sienne seule ; la lecture des précédentes reste.
fn block_version(kind: &str) -> Option<u64> {
    match kind {
        "heading" | "text" | "definition" | "example" | "illustration" | "schema" | "pictogram" => {
            Some(1)
        }
        _ => None,
    }
}

pub const MAX_TITLE_CHARS: usize = 200;
pub const MAX_BLOCKS: usize = 500;
/// Passages de mise en forme d'une fiche entière.
pub const MAX_SPANS: usize = 5000;
/// Bloc tel qu'il est écrit dans un fichier, vérifié avant d'être analysé.
const MAX_BLOCK_BYTES: usize = 1024 * 1024;
/// Images d'une fiche, répétitions comprises.
pub const MAX_PICTURES: usize = 12;
/// Description, légende et libellé d'un pictogramme : ce qu'ils accompagnent doit
/// tenir sur la même page.
pub const MAX_LABEL_CHARS: usize = 300;
/// Fiche encodée, sans ses images ni ses blocs inconnus.
pub const MAX_DOCUMENT_BYTES: usize = 200 * 1024;
/// Bloc inconnu, échappé comme dans un enregistrement de sauvegarde. Il y tient
/// avec l'image la plus grande.
pub const MAX_UNKNOWN_BYTES: usize = 1000 * 1024;
/// Fichier transféré, images comprises.
pub const MAX_FILE_BYTES: usize = 12 * 1024 * 1024;

/// Choix de police. Le client associe chacune à une police qu'il possède.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Font {
    #[default]
    Sans,
    Serif,
    Mono,
}

impl Font {
    fn name(self) -> &'static str {
        match self {
            Self::Sans => "sans",
            Self::Serif => "serif",
            Self::Mono => "mono",
        }
    }
}

/// Passage d'une seule mise en forme.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Span {
    pub text: String,
    pub bold: bool,
    pub highlight: bool,
    pub font: Font,
}

impl Span {
    pub fn plain(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..Self::default()
        }
    }
}

pub type Rich = Vec<Span>;

/// Image d'une illustration ou d'un schéma.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Figure {
    pub picture: Picture,
    /// Description, obligatoire : lue à la place de l'image.
    pub alt: String,
    /// Légende affichée, facultative.
    pub caption: String,
}

/// Bloc d'une version plus récente : gardé tel qu'il a été écrit, déplaçable et
/// supprimable, jamais modifiable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unknown {
    raw: String,
}

impl Unknown {
    pub fn raw(&self) -> &str {
        &self.raw
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    /// Niveau 1 à 3.
    Heading {
        level: u8,
        text: Rich,
    },
    Text(Rich),
    Definition {
        term: Rich,
        text: Rich,
    },
    Example(Rich),
    Illustration(Figure),
    Schema(Figure),
    /// `name` désigne le dessin (voir [`glyph`]), `label` l'accompagne.
    Pictogram {
        name: String,
        label: String,
    },
    Unknown(Unknown),
}

/// Dessin des pictogrammes connus. Un autre nom s'affiche par son seul libellé.
pub fn glyph(name: &str) -> Option<&'static str> {
    Some(match name {
        "attention" => "⚠",
        "important" => "★",
        "idee" => "💡",
        "question" => "❓",
        "valide" => "✔",
        "fleche" => "➜",
        _ => return None,
    })
}

/// Une fiche : titre et blocs dans l'ordre d'affichage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sheet {
    pub title: String,
    pub blocks: Vec<Block>,
}

/// Texte sans caractères de commande, hormis le retour à la ligne et la tabulation.
fn clean(value: &str) -> String {
    // Les autres fins de ligne et le saut de page deviennent un retour à la ligne.
    value
        .replace("\r\n", "\n")
        .replace(['\r', '\u{c}'], "\n")
        .chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
        .collect()
}

fn shows(value: &str) -> bool {
    !spaced(value).is_empty()
}

/// Passages vides retirés, voisins de même mise en forme réunis.
fn rich(spans: Rich) -> Rich {
    let mut merged: Rich = Vec::new();
    for mut span in spans {
        span.text = clean(&span.text);
        if span.text.is_empty() {
            continue;
        }
        match merged.last_mut() {
            Some(last)
                if (last.bold, last.highlight, last.font)
                    == (span.bold, span.highlight, span.font) =>
            {
                last.text.push_str(&span.text)
            }
            _ => merged.push(span),
        }
    }
    merged
}

fn joined(spans: &[Span]) -> String {
    spans.iter().map(|s| s.text.as_str()).collect()
}

fn written(spans: Rich) -> Result<Rich, Invalid> {
    let spans = rich(spans);
    if shows(&joined(&spans)) {
        Ok(spans)
    } else {
        Err(Invalid::SheetBlock)
    }
}

fn short(label: &str) -> Result<(), Invalid> {
    if label.chars().count() > MAX_LABEL_CHARS {
        return Err(Invalid::SheetTooLarge);
    }
    Ok(())
}

impl Figure {
    fn normalized(self) -> Result<Self, Invalid> {
        let alt = spaced(&self.alt);
        if alt.is_empty() {
            return Err(Invalid::SheetBlock);
        }
        let caption = spaced(&self.caption);
        short(&alt)?;
        short(&caption)?;
        Ok(Self {
            alt,
            caption,
            ..self
        })
    }
}

impl Block {
    fn normalized(self) -> Result<Self, Invalid> {
        Ok(match self {
            Self::Heading { level, text } => {
                if !(1..=3).contains(&level) {
                    return Err(Invalid::SheetBlock);
                }
                Self::Heading {
                    level,
                    text: written(text)?,
                }
            }
            Self::Text(text) => Self::Text(written(text)?),
            // Le terme est facultatif.
            Self::Definition { term, text } => Self::Definition {
                term: rich(term),
                text: written(text)?,
            },
            Self::Example(text) => Self::Example(written(text)?),
            Self::Illustration(figure) => Self::Illustration(figure.normalized()?),
            Self::Schema(figure) => Self::Schema(figure.normalized()?),
            Self::Pictogram { name, label } => {
                let label = spaced(&label);
                let named = (1..=40).contains(&name.len())
                    && name
                        .bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
                if !named || label.is_empty() {
                    return Err(Invalid::SheetBlock);
                }
                short(&label)?;
                Self::Pictogram { name, label }
            }
            unknown @ Self::Unknown(_) => unknown,
        })
    }

    fn spans(&self) -> usize {
        match self {
            Self::Heading { text, .. } | Self::Text(text) | Self::Example(text) => text.len(),
            Self::Definition { term, text } => term.len() + text.len(),
            _ => 0,
        }
    }

    fn figure(&self) -> Option<&Figure> {
        match self {
            Self::Illustration(figure) | Self::Schema(figure) => Some(figure),
            _ => None,
        }
    }

    /// Texte du bloc, sans mise en forme.
    fn plain(&self) -> String {
        match self {
            Self::Heading { text, .. } | Self::Text(text) | Self::Example(text) => joined(text),
            Self::Definition { term, text } if term.is_empty() => joined(text),
            Self::Definition { term, text } => format!("{} : {}", joined(term), joined(text)),
            Self::Illustration(figure) | Self::Schema(figure) if figure.caption.is_empty() => {
                format!("[{}]", figure.alt)
            }
            Self::Illustration(figure) | Self::Schema(figure) => {
                format!("[{}] {}", figure.alt, figure.caption)
            }
            Self::Pictogram { label, .. } => label.clone(),
            Self::Unknown(_) => "[Bloc non pris en charge par cette version]".into(),
        }
    }
}

impl Sheet {
    /// Fiche d'avant les blocs : son texte en un seul bloc, au caractère près.
    pub fn from_plain(title: impl Into<String>, body: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            blocks: vec![Block::Text(vec![Span::plain(body)])],
        }
    }

    /// Texte entier sans mise en forme, montré dans les bibliothèques et les J.
    pub fn plain(&self) -> String {
        let blocks: Vec<String> = self.blocks.iter().map(Block::plain).collect();
        blocks.join("\n\n")
    }

    /// Passages et images de la fiche, tels que comptés par ses bornes.
    pub(crate) fn weight(&self) -> (usize, usize) {
        (
            self.blocks.iter().map(Block::spans).sum(),
            self.blocks.iter().filter_map(Block::figure).count(),
        )
    }

    /// Bloc gardé à part, lu seul pour être vérifié.
    pub(crate) fn decode_kept(
        raw: &str,
        picture: &mut dyn FnMut(&Value) -> Option<Picture>,
    ) -> Result<Self, Invalid> {
        let mut spans = MAX_SPANS;
        Ok(Self {
            title: "-".into(),
            blocks: vec![decode_block(raw, &mut spans, picture)?],
        })
    }

    /// Déplace un bloc pour qu'il occupe la place `to`. Faux hors de la fiche.
    pub fn move_block(&mut self, from: usize, to: usize) -> bool {
        let inside = from < self.blocks.len() && to < self.blocks.len();
        if inside {
            let block = self.blocks.remove(from);
            self.blocks.insert(to, block);
        }
        inside
    }

    /// Saisie vérifiée : un titre, au moins un bloc, des tailles bornées.
    pub fn normalized(self) -> Result<Self, Invalid> {
        let title = spaced(&self.title);
        if title.is_empty() {
            return Err(Invalid::EmptySheetTitle);
        }
        if self.blocks.is_empty() {
            return Err(Invalid::EmptySheetBody);
        }
        let pictures = self.blocks.iter().filter_map(Block::figure).count();
        if title.chars().count() > MAX_TITLE_CHARS
            || self.blocks.len() > MAX_BLOCKS
            || pictures > MAX_PICTURES
        {
            return Err(Invalid::SheetTooLarge);
        }
        let blocks: Vec<Block> = self
            .blocks
            .into_iter()
            .map(Block::normalized)
            .collect::<Result<_, _>>()?;
        if blocks.iter().map(Block::spans).sum::<usize>() > MAX_SPANS {
            return Err(Invalid::SheetTooLarge);
        }
        let sheet = Self { title, blocks };
        let known = sheet.encode_with(&mut |_| json!(u32::MAX), &mut |_| {
            json!({ "part": u32::MAX }).to_string()
        });
        let oversized = |block: &Block| match block {
            Block::Unknown(unknown) => {
                Value::from(unknown.raw.as_str()).to_string().len() > MAX_UNKNOWN_BYTES
            }
            _ => false,
        };
        // Le dernier contrôle garantit qu'une fiche acceptée se transfère.
        if known.len() > MAX_DOCUMENT_BYTES
            || sheet.blocks.iter().any(oversized)
            || sheet.encode().len() > MAX_FILE_BYTES
        {
            return Err(Invalid::SheetTooLarge);
        }
        Ok(sheet)
    }

    /// Fichier à transférer, images comprises.
    pub fn encode(&self) -> String {
        self.encode_with(
            &mut |picture| json!({ "data": STANDARD.encode(picture.bytes()) }),
            &mut str::to_owned,
        )
    }

    /// Lit un fichier reçu : une donnée non fiable, revérifiée entièrement.
    pub fn decode(bytes: &[u8]) -> Result<Self, Invalid> {
        if bytes.len() > MAX_FILE_BYTES {
            return Err(Invalid::SheetTooLarge);
        }
        let text = std::str::from_utf8(bytes).map_err(|_| Invalid::SheetFormat)?;
        Self::decode_with(text, &mut inline_picture, &mut |_| None)?.normalized()
    }

    /// `picture` écrit la référence de chaque image, `unknown` ce qui tient la
    /// place de chaque bloc inconnu.
    pub(crate) fn encode_with(
        &self,
        picture: &mut dyn FnMut(&Picture) -> Value,
        unknown: &mut dyn FnMut(&str) -> String,
    ) -> String {
        let blocks: Vec<String> = self
            .blocks
            .iter()
            .map(|block| match block {
                // Rendu tel quel, au caractère près.
                Block::Unknown(kept) => unknown(&kept.raw),
                known => encode_block(known, picture),
            })
            .collect();
        format!(
            r#"{{"format":"{FORMAT}","version":{VERSION},"title":{},"blocks":[{}]}}"#,
            Value::from(self.title.as_str()),
            blocks.join(",")
        )
    }

    /// `picture` retrouve une image depuis sa référence, `part` un bloc gardé à
    /// part. Les valeurs ne sont pas jugées au-delà de leur forme.
    pub(crate) fn decode_with(
        text: &str,
        picture: &mut dyn FnMut(&Value) -> Option<Picture>,
        part: &mut dyn FnMut(i64) -> Option<String>,
    ) -> Result<Self, Invalid> {
        let envelope = at_most::<Envelope<'_>>(text, Invalid::SheetFormat)?.0;
        let field = |key: &str| envelope.get(key).map(|raw| raw.get());
        let format: Option<String> = field("format").and_then(|r| serde_json::from_str(r).ok());
        let version: Option<u64> = field("version").and_then(|r| serde_json::from_str(r).ok());
        let version = version.filter(|_| format.as_deref() == Some(FORMAT));
        match version.ok_or(Invalid::SheetFormat)? {
            0 => return Err(Invalid::SheetFormat),
            VERSION if envelope.len() == 4 => {}
            _ => return Err(Invalid::NewerSheet),
        }
        let title: String = field("title")
            .and_then(|r| serde_json::from_str(r).ok())
            .ok_or(Invalid::SheetFormat)?;
        let blocks = field("blocks").ok_or(Invalid::SheetFormat)?;
        let blocks = at_most::<Blocks<'_>>(blocks, Invalid::SheetFormat)?.0;
        let mut pictures = 0;
        let mut spans = MAX_SPANS;
        let blocks = blocks
            .iter()
            .map(|raw| {
                let kept = reference(raw.get())
                    .map(|number| part(number).ok_or(Invalid::SheetFormat))
                    .transpose()?;
                let raw = kept.as_deref().unwrap_or(raw.get());
                decode_block(raw, &mut spans, &mut |value| {
                    pictures += 1;
                    (pictures <= MAX_PICTURES).then(|| picture(value)).flatten()
                })
            })
            .collect::<Result<_, _>>()?;
        Ok(Self { title, blocks })
    }
}

/// Numéros des images que cite une rédaction enregistrée, directement ou par un
/// bloc gardé à part, que `part` retrouve. Ce qui est illisible ne cite rien. Un
/// bloc cité plusieurs fois n'est lu qu'une fois.
pub(crate) fn cited_pictures(
    document: &str,
    part: &mut dyn FnMut(i64) -> Option<String>,
) -> Vec<i64> {
    let blocks: Option<Vec<Box<RawValue>>> =
        serde_json::from_str::<BTreeMap<String, Box<RawValue>>>(document)
            .ok()
            .and_then(|fields| serde_json::from_str(fields.get("blocks")?.get()).ok());
    let mut kept = BTreeMap::new();
    blocks
        .unwrap_or_default()
        .iter()
        .filter_map(|block| match reference(block.get()) {
            Some(number) => *kept
                .entry(number)
                .or_insert_with(|| image_of(&part(number)?)),
            None => image_of(block.get()),
        })
        .collect()
}

/// Numéro de l'image d'un bloc, sans rien construire de ses autres champs.
fn image_of(block: &str) -> Option<i64> {
    struct Image;
    impl<'de> Visitor<'de> for Image {
        type Value = Option<i64>;

        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("un bloc")
        }

        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
            let mut image = None;
            while let Some(key) = map.next_key::<String>()? {
                if key == "image" {
                    image = serde_json::from_str(map.next_value::<&RawValue>()?.get()).ok();
                } else {
                    map.next_value::<IgnoredAny>()?;
                }
            }
            Ok(image)
        }
    }
    let mut input = serde_json::Deserializer::from_str(block);
    input.deserialize_map(Image).ok().flatten()
}

/// Un numéro de bloc, largement.
const MAX_REFERENCE_BYTES: usize = 64;
/// L'enveloppe a quatre champs ; une version plus récente en aura quelques-uns de
/// plus.
const MAX_ENVELOPE_FIELDS: usize = 16;

/// Liste ou objet lu élément par élément, et refusé au premier de trop : sa taille
/// ne décide jamais de la mémoire prise.
trait Bounded<'de>: Sized {
    fn read<D: Deserializer<'de>>(input: D, over: &mut bool) -> Result<Self, D::Error>;
}

fn at_most<'de, T: Bounded<'de>>(text: &'de str, invalid: Invalid) -> Result<T, Invalid> {
    let mut over = false;
    let mut input = serde_json::Deserializer::from_str(text);
    let read = T::read(&mut input, &mut over).and_then(|read| input.end().map(|()| read));
    read.map_err(|_| {
        if over {
            Invalid::SheetTooLarge
        } else {
            invalid
        }
    })
}

/// Lève le drapeau sans rien lire de l'élément.
struct Excess<'a>(&'a mut bool);

impl<'de> DeserializeSeed<'de> for Excess<'_> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, _: D) -> Result<(), D::Error> {
        *self.0 = true;
        Err(D::Error::custom("élément de trop"))
    }
}

struct Envelope<'de>(BTreeMap<String, &'de RawValue>);

impl<'de> Bounded<'de> for Envelope<'de> {
    fn read<D: Deserializer<'de>>(input: D, over: &mut bool) -> Result<Self, D::Error> {
        struct Fields<'a>(&'a mut bool);
        impl<'de> Visitor<'de> for Fields<'_> {
            type Value = Envelope<'de>;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("un objet")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut fields = BTreeMap::new();
                for _ in 0..MAX_ENVELOPE_FIELDS {
                    let Some((key, value)) = map.next_entry()? else {
                        return Ok(Envelope(fields));
                    };
                    fields.insert(key, value);
                }
                if map.next_key_seed(Excess(self.0))?.is_some() {
                    return Err(A::Error::custom("champ de trop"));
                }
                Ok(Envelope(fields))
            }
        }
        input.deserialize_map(Fields(over))
    }
}

struct Blocks<'de>(Vec<&'de RawValue>);

impl<'de> Bounded<'de> for Blocks<'de> {
    fn read<D: Deserializer<'de>>(input: D, over: &mut bool) -> Result<Self, D::Error> {
        struct Items<'a>(&'a mut bool);
        impl<'de> Visitor<'de> for Items<'_> {
            type Value = Blocks<'de>;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("une liste")
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let mut blocks = Vec::new();
                while blocks.len() < MAX_BLOCKS {
                    let Some(block) = seq.next_element()? else {
                        return Ok(Blocks(blocks));
                    };
                    blocks.push(block);
                }
                seq.next_element_seed(Excess(self.0))?;
                Ok(Blocks(blocks))
            }
        }
        input.deserialize_seq(Items(over))
    }
}

/// Image écrite dans le document lui-même.
pub(crate) fn inline_picture(value: &Value) -> Option<Picture> {
    let fields = value.as_object().filter(|f| f.len() == 1)?;
    let data = fields.get("data")?.as_str()?;
    Picture::new(&STANDARD.decode(data).ok()?)
}

/// Numéro d'un bloc gardé à part : `{"part":3}` et rien d'autre.
fn reference(raw: &str) -> Option<i64> {
    // Plus long, ce n'en est pas un : inutile d'en construire les champs.
    if raw.len() > MAX_REFERENCE_BYTES {
        return None;
    }
    let fields: BTreeMap<String, i64> = serde_json::from_str(raw).ok()?;
    fields.get("part").copied().filter(|_| fields.len() == 1)
}

fn encode_spans(spans: &[Span]) -> Value {
    spans
        .iter()
        .map(|span| {
            let mut fields = Map::new();
            fields.insert("t".into(), span.text.as_str().into());
            if span.bold {
                fields.insert("b".into(), true.into());
            }
            if span.highlight {
                fields.insert("h".into(), true.into());
            }
            if span.font != Font::Sans {
                fields.insert("font".into(), span.font.name().into());
            }
            Value::Object(fields)
        })
        .collect()
}

fn encode_block(block: &Block, picture: &mut dyn FnMut(&Picture) -> Value) -> String {
    let mut figure = |kind: &str, figure: &Figure| {
        json!({
            "type": kind,
            "v": block_version(kind),
            "image": picture(&figure.picture),
            "alt": figure.alt,
            "caption": figure.caption,
        })
    };
    let value = match block {
        Block::Heading { level, text } => {
            json!({ "type": "heading", "v": block_version("heading"), "level": level, "text": encode_spans(text) })
        }
        Block::Text(text) => {
            json!({ "type": "text", "v": block_version("text"), "text": encode_spans(text) })
        }
        Block::Definition { term, text } => json!({
            "type": "definition",
            "v": block_version("definition"),
            "term": encode_spans(term),
            "text": encode_spans(text),
        }),
        Block::Example(text) => {
            json!({ "type": "example", "v": block_version("example"), "text": encode_spans(text) })
        }
        Block::Illustration(value) => figure("illustration", value),
        Block::Schema(value) => figure("schema", value),
        Block::Pictogram { name, label } => {
            json!({ "type": "pictogram", "v": block_version("pictogram"), "name": name, "label": label })
        }
        Block::Unknown(unknown) => return unknown.raw.clone(),
    };
    value.to_string()
}

/// Champs d'un bloc de cette version. `None` s'il en porte un de plus : il vient
/// d'ailleurs et se garde entier.
fn fields<'a, const N: usize>(
    value: &'a Value,
    names: [&str; N],
) -> Result<Option<[&'a Value; N]>, Invalid> {
    let object = value.as_object().ok_or(Invalid::SheetFormat)?;
    let known = |key: &String| key == "type" || key == "v" || names.contains(&key.as_str());
    if !object.keys().all(known) {
        return Ok(None);
    }
    let found = names.map(|name| object.get(name));
    if found.iter().any(Option::is_none) {
        return Err(Invalid::SheetFormat);
    }
    Ok(Some(found.map(|value| value.unwrap_or(&Value::Null))))
}

fn string(value: &Value) -> Result<String, Invalid> {
    value
        .as_str()
        .map(str::to_owned)
        .ok_or(Invalid::SheetFormat)
}

/// `None` si un passage porte une mise en forme inconnue.
fn decode_spans(value: &Value) -> Result<Option<Rich>, Invalid> {
    let spans = value.as_array().ok_or(Invalid::SheetFormat)?;
    if spans.len() > MAX_SPANS {
        return Err(Invalid::SheetTooLarge);
    }
    let mut rich = Vec::new();
    for span in spans {
        let object = span.as_object().ok_or(Invalid::SheetFormat)?;
        let mut read = Span::plain(string(object.get("t").unwrap_or(&Value::Null))?);
        for (key, value) in object {
            match key.as_str() {
                "t" => {}
                "b" => read.bold = value.as_bool().ok_or(Invalid::SheetFormat)?,
                "h" => read.highlight = value.as_bool().ok_or(Invalid::SheetFormat)?,
                "font" => match value.as_str() {
                    Some("sans") => read.font = Font::Sans,
                    Some("serif") => read.font = Font::Serif,
                    Some("mono") => read.font = Font::Mono,
                    Some(_) => return Ok(None),
                    None => return Err(Invalid::SheetFormat),
                },
                _ => return Ok(None),
            }
        }
        rich.push(read);
    }
    Ok(Some(rich))
}

fn decode_block(
    raw: &str,
    spans: &mut usize,
    picture: &mut dyn FnMut(&Value) -> Option<Picture>,
) -> Result<Block, Invalid> {
    if raw.len() > MAX_BLOCK_BYTES {
        return Err(Invalid::SheetTooLarge);
    }
    let unknown = || Ok(Block::Unknown(Unknown { raw: raw.into() }));
    // Seuls le genre et la version sont lus avant de savoir le bloc connu : un bloc
    // plus récent peut être imbriqué à l'infini.
    let head: BTreeMap<String, Box<RawValue>> =
        serde_json::from_str(raw).map_err(|_| Invalid::SheetFormat)?;
    let kind: String = head
        .get("type")
        .and_then(|r| serde_json::from_str(r.get()).ok())
        .ok_or(Invalid::SheetFormat)?;
    let version: u64 = head
        .get("v")
        .and_then(|r| serde_json::from_str(r.get()).ok())
        .filter(|v| *v >= 1)
        .ok_or(Invalid::SheetFormat)?;
    if block_version(&kind).is_none_or(|known| version > known) {
        return unknown();
    }
    // JSON valide mais illisible ici (imbrication, nombre hors plage) : un ajout
    // d'ailleurs, à garder.
    let Ok(value) = serde_json::from_str::<Value>(raw) else {
        return unknown();
    };
    macro_rules! known {
        ($read:expr) => {
            match $read? {
                Some(read) => read,
                None => return unknown(),
            }
        };
    }
    let block = match kind.as_str() {
        "heading" => {
            let [level, text] = known!(fields(&value, ["level", "text"]));
            let level = level.as_u64().and_then(|n| u8::try_from(n).ok());
            Block::Heading {
                level: level.ok_or(Invalid::SheetFormat)?,
                text: known!(decode_spans(text)),
            }
        }
        "text" | "example" => {
            let [text] = known!(fields(&value, ["text"]));
            let text = known!(decode_spans(text));
            if kind == "text" {
                Block::Text(text)
            } else {
                Block::Example(text)
            }
        }
        "definition" => {
            let [term, text] = known!(fields(&value, ["term", "text"]));
            Block::Definition {
                term: known!(decode_spans(term)),
                text: known!(decode_spans(text)),
            }
        }
        "illustration" | "schema" => {
            let [image, alt, caption] = known!(fields(&value, ["image", "alt", "caption"]));
            let figure = Figure {
                picture: picture(image).ok_or(Invalid::SheetImage)?,
                alt: string(alt)?,
                caption: string(caption)?,
            };
            if kind == "schema" {
                Block::Schema(figure)
            } else {
                Block::Illustration(figure)
            }
        }
        _ => {
            let [name, label] = known!(fields(&value, ["name", "label"]));
            Block::Pictogram {
                name: string(name)?,
                label: string(label)?,
            }
        }
    };
    // Seul un bloc reconnu compte : un bloc gardé tel quel ne pèse pas plus à la
    // lecture qu'à l'écriture.
    *spans = spans
        .checked_sub(block.spans())
        .ok_or(Invalid::SheetTooLarge)?;
    Ok(block)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// La liste des blocs et l'enveloppe s'arrêtent au premier élément de trop, sans
    /// lire la suite, ici inachevée.
    #[test]
    fn stops_at_the_first_block_or_field_too_many() {
        let block = r#"{"type":"x","v":1}"#;
        let head = r#"{"format":"memora.fiche","version":1,"title":"t","blocks":["#;
        let blocks = |count| vec![block; count].join(",");
        let decode = |text: &str| Sheet::decode_with(text, &mut |_| None, &mut |_| None);
        let full = decode(&format!("{head}{}]}}", blocks(MAX_BLOCKS)));
        assert_eq!(full.map(|sheet| sheet.blocks.len()), Ok(MAX_BLOCKS));
        let over = format!("{head}{}]}}", blocks(MAX_BLOCKS + 1));
        assert_eq!(decode(&over), Err(Invalid::SheetTooLarge));
        let unfinished = format!("[{},[[[[", blocks(MAX_BLOCKS));
        assert_eq!(
            at_most::<Blocks<'_>>(&unfinished, Invalid::SheetFormat).err(),
            Some(Invalid::SheetTooLarge)
        );
        let fields: Vec<String> = (0..=MAX_ENVELOPE_FIELDS)
            .map(|n| format!(r#""{n}":0"#))
            .collect();
        let wide = format!("{{{}}}", fields.join(","));
        assert_eq!(decode(&wide), Err(Invalid::SheetTooLarge));
    }

    /// Une image citée par un bloc gardé à part compte comme les autres, sinon la
    /// sauvegarde la croirait retirée de la fiche.
    #[test]
    fn finds_the_pictures_cited_directly_or_by_a_kept_block() {
        let document = r#"{"blocks":[{"type":"schema","image":1},{"part":2},{"part":3},
            {"type":"text","text":[]}]}"#;
        let kept = |number| match number {
            2 => Some(r#"{"type":"schema","image":4}"#.to_owned()),
            _ => Some(r#"{"type":"video","image":{"data":""}}"#.to_owned()),
        };
        assert_eq!(cited_pictures(document, &mut { kept }), [1, 4]);
        let mut read = 0;
        let repeated = format!(r#"{{"blocks":[{}]}}"#, vec![r#"{"part":2}"#; 500].join(","));
        let cited = cited_pictures(&repeated, &mut |number| {
            read += 1;
            kept(number)
        });
        assert_eq!((cited.len(), read), (500, 1));
        assert!(cited_pictures("abime", &mut { kept }).is_empty());
    }
}
