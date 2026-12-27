//! What the pages say: one for each concept that stands for itself, one for
//! each claim, one for each chat and note (`sources.rs`), and an index.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use rikuri_domain::{AnyId, ClaimId, ConceptId, DeletionUnitId, PrivacyClass, SpaceId};
use rikuri_knowledge::{
    self as knowledge, Claim, ClaimStatus, Concept, Node, Relation, RelationStatus,
};
use rikuri_sources::{self as sources, Reader};

use crate::error::ProjectionError;
use crate::markdown::{excerpt, file_name, inline, link, property, quote, time};

/// Which rules wrote a page. A change to what pages look like is a new one.
pub const GENERATOR: &str = "rikuri-projection/3";

pub(crate) const CONCEPTS: &str = "concepts";
pub(crate) const CLAIMS: &str = "claims";
pub(crate) const CHATS: &str = "chats";
pub(crate) const NOTES: &str = "notes";
/// The folders pages are in, besides the top.
pub(crate) const FOLDERS: [&str; 4] = [CONCEPTS, CLAIMS, CHATS, NOTES];
const INDEX: &str = "Index.md";

const FOOTER: &str = "*Written by Rikuri from its records. A change made here is kept aside \
                      when the page is next written, and does not change the records.*\n";
const WITHHELD: &str = "*Something that belongs here is marked secret and is not written out.*\n";

/// One page, and what it was made from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    /// Its place in the folder, with `/`.
    pub path: String,
    pub text: String,
    /// The concept, claim, chat or note it is about; none for the index.
    pub record: Option<AnyId>,
    /// Everything whose words are on it.
    pub sources: Vec<AnyId>,
    /// The deletion units those are in.
    pub units: Vec<DeletionUnitId>,
    /// The strictest class of all of them (PRD SEC-023).
    pub privacy_class: PrivacyClass,
}

/// All pages of a space.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rendered {
    pub pages: Vec<Page>,
    /// Concepts, claims, chats and notes that have no page because they are
    /// secret.
    pub withheld: usize,
}

/// Something that has a page or, being secret, does not.
struct Subject {
    label: String,
    path: String,
    made_from: MadeFrom,
}

/// The records a text is made from, and how private that makes it.
#[derive(Clone)]
pub(crate) struct MadeFrom {
    ids: BTreeSet<AnyId>,
    units: BTreeSet<DeletionUnitId>,
    class: PrivacyClass,
}

impl MadeFrom {
    fn nothing() -> MadeFrom {
        MadeFrom {
            ids: BTreeSet::new(),
            units: BTreeSet::new(),
            class: PrivacyClass::Normal,
        }
    }

    pub(crate) fn of(id: AnyId, unit: Option<DeletionUnitId>, class: PrivacyClass) -> MadeFrom {
        MadeFrom {
            ids: BTreeSet::from([id]),
            units: unit.into_iter().collect(),
            class,
        }
    }

    fn add(&mut self, other: &MadeFrom) {
        self.ids.extend(&other.ids);
        self.units.extend(&other.units);
        self.class = self.class.combine(other.class);
    }

    fn is_secret(&self) -> bool {
        self.class == PrivacyClass::Secret
    }
}

/// A concept with every concept merged into it.
struct Whole {
    concept: Concept,
    names: Vec<String>,
}

/// Writes the pages of `space`, which must be in the reader's scope: outside
/// it there is nothing.
pub fn render(reader: &Reader<'_, '_>, space: SpaceId) -> Result<Rendered, ProjectionError> {
    let (tx, scope) = (reader.tx, reader.scope);
    let mut concepts = knowledge::list_concepts(tx, scope, u32::MAX)?;
    concepts.retain(|c| c.space_id == space);
    let mut claims = knowledge::list_claims(tx, scope, u32::MAX)?;
    claims.retain(|c| c.space_id == space);

    let mut stands: BTreeMap<ConceptId, ConceptId> = BTreeMap::new();
    let mut wholes: BTreeMap<ConceptId, Whole> = BTreeMap::new();
    let mut made: BTreeMap<Node, MadeFrom> = BTreeMap::new();
    // those that stand for themselves first, so that theirs is the label
    concepts.sort_by_key(|c| (c.merged_into.is_some(), c.id));
    for c in concepts {
        let to = knowledge::resolve_concept(tx, scope, c.id)?.unwrap_or(c.id);
        stands.insert(c.id, to);
        let from = MadeFrom::of(c.id.into(), c.deletion_unit, c.privacy_class);
        made.entry(Node::Concept(to))
            .or_insert_with(MadeFrom::nothing)
            .add(&from);
        let aliases = knowledge::aliases(tx, scope, c.id)?;
        let label = c.label.clone();
        let whole = wholes.entry(to).or_insert(Whole {
            concept: c,
            names: vec![],
        });
        for name in std::iter::once(label).chain(aliases.into_iter().map(|a| a.alias)) {
            if name != whole.concept.label && !whole.names.contains(&name) {
                whole.names.push(name);
            }
        }
    }
    for c in &claims {
        let from = MadeFrom::of(c.id.into(), c.deletion_unit, c.privacy_class);
        made.insert(Node::Claim(c.id), from);
    }

    let mut texts: BTreeMap<ClaimId, &Claim> = BTreeMap::new();
    let mut about: BTreeMap<ConceptId, Vec<&Claim>> = BTreeMap::new();
    let mut superseded_by: BTreeMap<ClaimId, Vec<&Claim>> = BTreeMap::new();
    for c in &claims {
        texts.insert(c.id, c);
        // two subjects may be one concept by now
        let subjects: BTreeSet<_> = c.subjects.iter().filter_map(|s| stands.get(s)).collect();
        for subject in subjects {
            about.entry(*subject).or_default().push(c);
        }
        if let Some(later) = c.superseded_by {
            superseded_by.entry(later).or_default().push(c);
        }
    }

    let tags = Tags::of(made.keys().map(ulid));
    let mut site = Site {
        stands,
        subjects: BTreeMap::new(),
        evidence: BTreeMap::new(),
    };
    for (node, made_from) in made {
        let (label, folder) = match node {
            Node::Concept(id) => match wholes.get(&id) {
                Some(w) => (w.concept.label.clone(), CONCEPTS),
                None => continue,
            },
            Node::Claim(id) => match texts.get(&id) {
                Some(c) => (excerpt(&c.text), CLAIMS),
                None => continue,
            },
            // these have pages of their own kind (`sources.rs`)
            Node::Span(_) | Node::Source(_) => continue,
        };
        let path = format!(
            "{folder}/{} {}.md",
            file_name(&label),
            tags.tag(ulid(&node))
        );
        let subject = Subject {
            label,
            path,
            made_from,
        };
        site.subjects.insert(node, subject);
    }

    let mut pages = Vec::new();
    for (id, whole) in &wholes {
        let node = Node::Concept(*id);
        let about = about.remove(id).unwrap_or_default();
        let relations = knowledge::relations_of(tx, scope, node, u32::MAX)?;
        site.learn(reader, &relations)?;
        pages.extend(site.concept(node, whole, &about, &relations));
    }
    for claim in &claims {
        let node = Node::Claim(claim.id);
        let relations = knowledge::relations_of(tx, scope, node, u32::MAX)?;
        site.learn(reader, &relations)?;
        let earlier = superseded_by.remove(&claim.id).unwrap_or_default();
        pages.extend(site.claim(node, claim, &earlier, &relations));
    }
    let given = crate::sources::render(reader, space)?;
    let withheld = site.subjects.len() - pages.len() + given.withheld;
    let has = |folder: &str| given.pages.iter().any(|p| p.path.starts_with(folder));
    let folders: Vec<&str> = [CHATS, NOTES].into_iter().filter(|f| has(f)).collect();
    let index = site.index(&claims, &folders, withheld);
    pages.extend(given.pages);
    pages.push(index);
    Ok(Rendered { pages, withheld })
}

/// The end of an ID, which tells pages of the same name apart: the last
/// characters, or all of it where two records share those.
pub(crate) struct Tags {
    shared: HashSet<String>,
}

impl Tags {
    const CHARS: usize = 6;

    /// For records with these ULIDs.
    pub(crate) fn of(ids: impl Iterator<Item = String>) -> Tags {
        let (mut seen, mut shared) = (HashSet::new(), HashSet::new());
        for id in ids {
            let tag = Tags::short(&id).to_owned();
            if !seen.insert(tag.clone()) {
                shared.insert(tag);
            }
        }
        Tags { shared }
    }

    pub(crate) fn short(id: &str) -> &str {
        &id[id.len() - Tags::CHARS..]
    }

    pub(crate) fn tag(&self, id: String) -> String {
        let tag = Tags::short(&id);
        match self.shared.contains(tag) {
            true => id,
            false => tag.to_owned(),
        }
    }
}

fn ulid(node: &Node) -> String {
    match node {
        Node::Concept(id) => id.ulid().to_string(),
        Node::Claim(id) => id.ulid().to_string(),
        Node::Span(id) => id.ulid().to_string(),
        Node::Source(id) => id.ulid().to_string(),
    }
}

struct Site {
    /// Which concept each concept is now.
    stands: BTreeMap<ConceptId, ConceptId>,
    subjects: BTreeMap<Node, Subject>,
    /// What to call each source or passage that a relation names. Never its
    /// title or words: those are on its own page only, and go when that goes.
    /// Nor its ID, by which [`crate::Folder::left`] finds copies of that page:
    /// the relation's stands there, and leads to it.
    evidence: BTreeMap<Node, String>,
}

/// A page being written. Whatever it shows adds its records and class.
struct Draft<'a> {
    site: &'a Site,
    up: &'static str,
    body: String,
    made_from: MadeFrom,
    withheld: bool,
}

impl<'a> Draft<'a> {
    fn new(site: &'a Site, up: &'static str, made_from: MadeFrom) -> Draft<'a> {
        Draft {
            site,
            up,
            body: String::new(),
            made_from,
            withheld: false,
        }
    }

    /// A link to what `node` is now; none, and a note on the page, if that
    /// is secret.
    fn link(&mut self, node: Node) -> Option<String> {
        let subject = self.site.subjects.get(&self.site.now(node))?;
        if subject.made_from.is_secret() {
            self.withheld = true;
            return None;
        }
        self.made_from.add(&subject.made_from);
        Some(link(&subject.label, self.up, &subject.path))
    }

    fn section(&mut self, heading: &str, items: Vec<String>) {
        if !items.is_empty() {
            self.body.push_str(&format!("\n## {heading}\n\n"));
            for item in items {
                self.body.push_str(&format!("- {item}\n"));
            }
        }
    }

    fn links(&mut self, nodes: impl Iterator<Item = Node>) -> Vec<String> {
        nodes.filter_map(|n| self.link(n)).collect()
    }

    fn claims<'c>(&mut self, claims: impl IntoIterator<Item = &'c Claim>) -> Vec<String> {
        let mut items = vec![];
        for c in claims {
            if let Some(link) = self.link(Node::Claim(c.id)) {
                let superseded = match c.status {
                    ClaimStatus::Active => "",
                    ClaimStatus::Superseded => ", superseded",
                };
                items.push(format!("{link} ({}{superseded})", c.claim_type));
            }
        }
        items
    }

    /// The relations of `here` that nobody rejected.
    fn relations(&mut self, here: Node, relations: &[Relation]) -> Vec<String> {
        let mut items = vec![];
        for r in relations {
            if r.status == RelationStatus::Rejected {
                continue;
            }
            if r.privacy_class == PrivacyClass::Secret {
                self.withheld = true;
                continue;
            }
            let outward = self.site.now(r.from) == here;
            let other = if outward { r.to } else { r.from };
            let other = match self.site.evidence.get(&other) {
                Some(name) => format!("{name} (`{}`)", r.id),
                None => match self.link(other) {
                    Some(link) => link,
                    None => continue,
                },
            };
            self.made_from
                .add(&MadeFrom::of(r.id.into(), r.deletion_unit, r.privacy_class));
            let kind = r.kind.as_str().replace('_', " ");
            let mut item = match outward || r.kind.is_mutual() {
                true => format!("{kind} {other}"),
                false => format!("{other} {kind} this"),
            };
            let mut notes = vec![];
            if r.status == RelationStatus::Proposed {
                notes.push("proposed, not accepted".to_owned());
            }
            if let Some(strength) = r.strength_permille {
                notes.push(format!("strength {}", percent(strength)));
            }
            notes.extend(r.valid_from.map(|t| format!("from {}", time(t))));
            notes.extend(r.valid_to.map(|t| format!("until {}", time(t))));
            if !notes.is_empty() {
                item.push_str(&format!(" ({})", notes.join(", ")));
            }
            items.push(item);
        }
        items
    }

    fn page(self, path: String, record: Option<AnyId>, properties: &[(&str, String)]) -> Page {
        let (body, withheld) = (self.body, self.withheld);
        page(path, record, properties, body, withheld, self.made_from)
    }
}

/// The page with this `body` between its properties and the footer.
pub(crate) fn page(
    path: String,
    record: Option<AnyId>,
    properties: &[(&str, String)],
    body: String,
    withheld: bool,
    made_from: MadeFrom,
) -> Page {
    let mut text = "---\n".to_owned();
    for (name, value) in properties {
        text.push_str(&format!("{name}: {value}\n"));
    }
    let class = made_from.class;
    text.push_str(&format!(
        "privacy: {class}\ngenerator: {GENERATOR}\n---\n\n{body}\n"
    ));
    if withheld {
        text.push_str(WITHHELD);
        text.push('\n');
    }
    text.push_str(FOOTER);
    Page {
        path,
        text,
        record,
        sources: made_from.ids.into_iter().collect(),
        units: made_from.units.into_iter().collect(),
        privacy_class: class,
    }
}

impl Site {
    /// Finds what to call the evidence in `relations`.
    fn learn(
        &mut self,
        reader: &Reader<'_, '_>,
        relations: &[Relation],
    ) -> Result<(), ProjectionError> {
        for node in relations.iter().flat_map(|r| [r.from, r.to]) {
            let (source, passage) = match node {
                Node::Concept(_) | Node::Claim(_) => continue,
                Node::Span(id) => {
                    let span = sources::get_span(reader.tx, reader.scope, id)?;
                    (span.source_id, "a passage of ")
                }
                Node::Source(id) => (id, ""),
            };
            let source = sources::get_source(reader.tx, reader.scope, source)?;
            let kind = match source.kind.is_conversation() {
                true => "a chat",
                false => "a note",
            };
            let gone = match source.forgotten_at {
                Some(_) => " that was forgotten",
                None => "",
            };
            self.evidence.insert(node, format!("{passage}{kind}{gone}"));
        }
        Ok(())
    }

    /// What a relation's or claim's end is after any merge.
    fn now(&self, node: Node) -> Node {
        match node {
            Node::Concept(id) => Node::Concept(self.stands.get(&id).copied().unwrap_or(id)),
            claim => claim,
        }
    }

    /// The subject of a page to write, unless it is secret.
    fn open(&self, node: Node) -> Option<(&Subject, Draft<'_>)> {
        let subject = self.subjects.get(&node)?;
        let made_from = subject.made_from.clone();
        (!made_from.is_secret()).then(|| (subject, Draft::new(self, "../", made_from)))
    }

    fn concept(
        &self,
        node: Node,
        whole: &Whole,
        about: &[&Claim],
        relations: &[Relation],
    ) -> Option<Page> {
        let (subject, mut draft) = self.open(node)?;
        let c = &whole.concept;
        draft.body = format!("# {}\n", inline(&c.label));
        let claims = draft.claims(about.iter().copied());
        draft.section("Claims", claims);
        let relations = draft.relations(node, relations);
        draft.section("Relations", relations);
        let names: Vec<String> = whole.names.iter().map(|n| property(n)).collect();
        Some(draft.page(
            subject.path.clone(),
            Some(c.id.into()),
            &[
                ("kind", "concept".into()),
                ("id", c.id.to_string()),
                ("label", property(&c.label)),
                ("language", property(&c.language)),
                ("aliases", format!("[{}]", names.join(", "))),
                ("status", c.status.to_string()),
                ("created_by", c.created_by.to_string()),
                ("created_at", time(c.created_at)),
            ],
        ))
    }

    fn claim(
        &self,
        node: Node,
        c: &Claim,
        earlier: &[&Claim],
        relations: &[Relation],
    ) -> Option<Page> {
        let (subject, mut draft) = self.open(node)?;
        draft.body = format!("# {}\n\n{}", inline(&subject.label), quote(&c.text));
        let about: BTreeSet<Node> = c
            .subjects
            .iter()
            .map(|s| self.now(Node::Concept(*s)))
            .collect();
        let about = draft.links(about.into_iter());
        draft.section("About", about);
        let later = draft.links(c.superseded_by.into_iter().map(Node::Claim));
        draft.section("Superseded by", later);
        let earlier = draft.links(earlier.iter().map(|e| Node::Claim(e.id)));
        draft.section("Supersedes", earlier);
        let relations = draft.relations(node, relations);
        draft.section("Relations", relations);
        let mut properties = vec![
            ("kind", "claim".into()),
            ("id", c.id.to_string()),
            ("type", c.claim_type.to_string()),
            ("status", c.status.to_string()),
            ("asserted_by", c.asserted_by.to_string()),
            ("created_by", c.created_by.to_string()),
            ("observed_at", time(c.observed_at)),
            ("recorded_at", time(c.recorded_at)),
        ];
        properties.extend(c.confidence_permille.map(|p| ("confidence", percent(p))));
        properties.extend(c.valid_from.map(|t| ("valid_from", time(t))));
        properties.extend(c.valid_to.map(|t| ("valid_to", time(t))));
        properties.extend(c.origin_node.as_ref().map(|o| ("origin", property(o))));
        Some(draft.page(subject.path.clone(), Some(c.id.into()), &properties))
    }

    fn index(&self, claims: &[Claim], folders: &[&str], withheld: usize) -> Page {
        let mut draft = Draft::new(self, "", MadeFrom::nothing());
        draft.body = "# What Rikuri knows\n".into();
        let mut concepts: Vec<(&Node, &Subject)> = self
            .subjects
            .iter()
            .filter(|(node, _)| matches!(node, Node::Concept(_)))
            .collect();
        concepts.sort_by_key(|(_, s)| s.label.to_lowercase());
        let concepts = draft.links(concepts.into_iter().map(|(node, _)| *node));
        draft.section("Concepts", concepts);
        // those no page of a concept leads to
        let shown = |s: &ConceptId| {
            let subject = self.subjects.get(&self.now(Node::Concept(*s)));
            subject.is_some_and(|s| !s.made_from.is_secret())
        };
        let others = claims.iter().filter(|c| !c.subjects.iter().any(shown));
        let others = draft.claims(others);
        draft.section("Other claims", others);
        // no title: each is on its own page only, and goes when that goes
        let folders = folders
            .iter()
            .map(|f| format!("in the folder `{f}`, one page each"));
        draft.section("Chats and notes", folders.collect());
        draft.withheld = withheld > 0;
        draft.page(INDEX.into(), None, &[("kind", "index".into())])
    }
}

fn percent(permille: u16) -> String {
    match permille % 10 {
        0 => format!("{}%", permille / 10),
        rest => format!("{}.{rest}%", permille / 10),
    }
}
