//! The folder of generated pages, and replacing them without losing what
//! somebody changed (Architecture §20.3.1).
//!
//! The manifest says, for each page, the text or texts of ours that may be
//! there. A file that is none of them is an edit: it is handed to the caller
//! to keep, and only then replaced. A page is replaced by moving it aside,
//! looking at it again there, and putting the new one where nothing is; so an
//! editor that saves at any moment is noticed, not overwritten. What was
//! moved aside is looked at once more, at the next build, before it goes.
//!
//! A stop at any point leaves a state from which the next build goes on.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};

use rikuri_domain::{AnyId, DeletionUnitId, PrivacyClass};
use serde::{Deserialize, Serialize};

use crate::error::{ProjectionError, at};
use crate::pages::{FOLDERS, GENERATOR, Page, Tags};

/// Largest file that is taken for a page, changed or not.
pub const MAX_PAGE_BYTES: usize = 32 * 1024 * 1024;

const PAGES: &str = "projection";
const WORK: &str = "projection-work";
const MANIFEST: &str = "projection.json";
const VERSION: u32 = 1;

/// A text we wrote, and what it was made from: what an edit is an edit of.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Base {
    pub generator: String,
    pub record: Option<AnyId>,
    pub sources: Vec<AnyId>,
    pub units: Vec<DeletionUnitId>,
    pub privacy_class: PrivacyClass,
    /// Of `text`, so that a damaged manifest is not believed.
    pub blake3: String,
    pub text: String,
}

impl Base {
    fn of(page: &Page) -> Base {
        Base {
            generator: GENERATOR.into(),
            record: page.record,
            sources: page.sources.clone(),
            units: page.units.clone(),
            privacy_class: page.privacy_class,
            blake3: hash(page.text.as_bytes()),
            text: page.text.clone(),
        }
    }
}

/// A page that somebody changed.
#[derive(Debug, Clone, Copy)]
pub struct Edit<'a> {
    pub path: &'a str,
    pub text: &'a str,
    pub base: &'a Base,
}

/// A place in the folder that was left as it is, and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Blocked {
    pub path: String,
    pub reason: String,
}

/// What a build did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    pub written: usize,
    pub unchanged: usize,
    pub removed: usize,
    /// Edits the caller kept.
    pub kept: usize,
    pub blocked: Vec<Blocked>,
    /// Files and folders that are not ours and in nobody's way.
    pub unknown: Vec<String>,
    /// Whether there was a manifest that could not be read: every page that
    /// differs is then `blocked`.
    pub history_lost: bool,
}

/// What a build would find.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Status {
    /// Whether there was ever a build.
    pub built: bool,
    pub current: usize,
    /// Pages to write, replace or remove.
    pub outdated: usize,
    pub edited: Vec<String>,
    pub blocked: Vec<Blocked>,
    pub unknown: Vec<String>,
    pub history_lost: bool,
}

/// What is about to happen to a file, for tests that stop or interfere there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// A file left by an earlier build goes.
    Tidy,
    /// The manifest is replaced.
    Save,
    /// A new page is written beside the folder.
    Stage,
    /// The page there now is moved aside.
    Move,
    /// What was moved is looked at again.
    Compare,
    /// It had changed, and goes back.
    PutBack,
    /// The new page gets its name.
    Publish,
}

/// Keeps an edit, or says why it cannot.
type Keep<'a> = dyn FnMut(&Edit<'_>) -> Result<(), String> + 'a;
type Watch<'a> = dyn FnMut(Step, &Path) -> io::Result<()> + 'a;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    version: u32,
    /// The texts of ours a page may hold: one, or during a build the old and
    /// the new.
    pages: BTreeMap<String, Vec<Base>>,
    /// Files in the work folder that were pages.
    aside: BTreeMap<String, Aside>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Aside {
    path: String,
    base: Base,
    /// Moved by a build before the last one, and could not be cleared since.
    earlier: bool,
}

impl Default for Manifest {
    fn default() -> Manifest {
        Manifest {
            version: VERSION,
            pages: BTreeMap::new(),
            aside: BTreeMap::new(),
        }
    }
}

impl Manifest {
    /// Whether this is one we wrote: it names files to replace and remove,
    /// so nothing in it is taken on trust.
    fn is_sound(&self) -> bool {
        let page = is_page_path;
        let base = |b: &Base| b.blake3 == hash(b.text.as_bytes());
        self.version == VERSION
            && self
                .pages
                .iter()
                .all(|(path, texts)| page(path) && !texts.is_empty() && texts.iter().all(base))
            && self
                .aside
                .iter()
                .all(|(name, a)| old_name(name).is_some() && page(&a.path) && base(&a.base))
    }
}

/// What is at a page's place.
enum Found {
    Nothing,
    /// The page that should be there.
    Current,
    /// Another text of ours.
    Ours(Base),
    Edited {
        text: String,
        base: Base,
    },
    /// Something we do not touch.
    Blocked(String),
}

struct Place<'a> {
    path: String,
    wanted: Option<&'a Page>,
    /// Our texts that may be there.
    accepted: Vec<Base>,
    found: Found,
}

/// A page to write, replace or remove.
struct Job<'a> {
    path: String,
    wanted: Option<&'a Page>,
    accepted: Vec<Base>,
    there: Option<There>,
}

/// What is at a page's place, ours or kept, and its name once moved aside.
struct There {
    text: String,
    base: Base,
    aside: String,
}

enum Done {
    Yes,
    /// Somebody else was there at the same time.
    Raced(&'static str),
}

/// The projection in a Rikuri home.
#[derive(Debug, Clone)]
pub struct Folder {
    /// `HOME/knowledge` (Architecture §21).
    root: PathBuf,
}

impl Folder {
    pub fn new(home: &Path) -> Folder {
        Folder {
            root: home.join("knowledge"),
        }
    }

    /// Where the pages are.
    pub fn pages(&self) -> PathBuf {
        self.root.join(PAGES)
    }

    fn work(&self) -> PathBuf {
        self.root.join(WORK)
    }

    /// Compares the folder with `pages`, and changes nothing.
    pub fn status(&self, pages: &[Page]) -> Result<Status, ProjectionError> {
        let (manifest, history_lost) = self.manifest()?;
        let mut status = Status {
            built: history_lost || manifest.is_some(),
            history_lost,
            ..Status::default()
        };
        let (places, unknown) = self.look(&manifest.unwrap_or_default(), pages)?;
        status.unknown = unknown;
        for p in places {
            match (p.found, p.wanted) {
                (Found::Nothing, None) => {}
                (Found::Current, _) => status.current += 1,
                (Found::Nothing | Found::Ours(_), _) => status.outdated += 1,
                (Found::Edited { .. }, _) => status.edited.push(p.path),
                (Found::Blocked(reason), _) => status.blocked.push(Blocked {
                    path: p.path,
                    reason,
                }),
            }
        }
        Ok(status)
    }

    /// Makes the folder hold `pages`. Each page somebody changed goes to
    /// `keep` first; if that fails it stays as it is.
    pub fn build(
        &self,
        pages: &[Page],
        keep: &mut Keep<'_>,
        watch: &mut Watch<'_>,
    ) -> Result<Report, ProjectionError> {
        for dir in [self.root.clone(), self.work(), self.pages()] {
            own_dir(&dir)?;
        }
        for folder in FOLDERS {
            own_dir(&self.pages().join(folder))?;
        }
        let (before, history_lost) = self.manifest()?;
        let mut before = before.unwrap_or_default();
        self.settle(&mut before, watch)?;
        let (places, unknown) = self.look(&before, pages)?;
        let mut report = Report {
            unknown,
            history_lost,
            ..Report::default()
        };
        let mut after = Manifest {
            aside: self.tidy(&before, keep, watch, &mut report)?,
            ..Manifest::default()
        };

        let mut jobs: Vec<Job<'_>> = Vec::new();
        for p in places {
            let there = match p.found {
                Found::Nothing if p.wanted.is_none() => continue,
                Found::Nothing => None,
                Found::Ours(base) => Some((base.text.clone(), base)),
                Found::Current => {
                    report.unchanged += 1;
                    after
                        .pages
                        .extend(p.wanted.map(|w| (p.path, vec![Base::of(w)])));
                    continue;
                }
                Found::Edited { text, base } => {
                    let edit = Edit {
                        path: &p.path,
                        text: &text,
                        base: &base,
                    };
                    match keep(&edit) {
                        Ok(()) => {
                            report.kept += 1;
                            Some((text, base))
                        }
                        Err(why) => {
                            let reason =
                                format!("it was changed, and the change was not kept: {why}");
                            leave(&mut report, &mut after, p.path, reason, p.accepted);
                            continue;
                        }
                    }
                }
                Found::Blocked(reason) => {
                    leave(&mut report, &mut after, p.path, reason, p.accepted);
                    continue;
                }
            };
            let there = there.map(|(text, base)| There {
                aside: self.free_name(text.as_bytes(), &after),
                text,
                base,
            });
            // from here on the name is taken
            after.aside.extend(there.iter().map(|t| {
                let (path, base) = (p.path.clone(), t.base.clone());
                let aside = Aside {
                    path,
                    base,
                    earlier: false,
                };
                (t.aside.clone(), aside)
            }));
            jobs.push(Job {
                path: p.path,
                wanted: p.wanted,
                accepted: p.accepted,
                there,
            });
        }

        // before anything moves: from here on both the old and the new text
        // of a page are ours
        let mut during = after.clone();
        for job in &jobs {
            let mut texts = match job.there {
                Some(_) => job.accepted.clone(),
                None => vec![],
            };
            texts.extend(job.wanted.map(Base::of));
            during.pages.insert(job.path.clone(), texts);
        }
        if during != before {
            self.save(&during, watch)?;
        }
        for job in jobs {
            match self.replace(&job, watch)? {
                Done::Yes => match job.wanted {
                    Some(page) => {
                        report.written += 1;
                        after.pages.insert(job.path, vec![Base::of(page)]);
                    }
                    None => report.removed += 1,
                },
                Done::Raced(why) => {
                    leave(&mut report, &mut after, job.path, why.into(), job.accepted);
                }
            }
        }
        sync_dir(&self.pages())?;
        for folder in FOLDERS {
            sync_dir(&self.pages().join(folder))?;
        }
        if after != during || !self.root.join(MANIFEST).exists() {
            self.save(&after, watch)?;
        }
        Ok(report)
    }

    /// Removes the pages moved aside. One that an editor wrote to since is
    /// not cleared but kept at the next build.
    pub fn clear(&self) -> Result<(), ProjectionError> {
        let names = names(&self.work())?;
        // the names hold a hash of the words
        let (Some(mut manifest), _) = self.manifest()? else {
            return self.clear_files(&names);
        };
        self.settle(&mut manifest, &mut |_, _| Ok(()))?;
        self.clear_files(&names)?;
        let held = manifest.aside.len();
        manifest
            .aside
            .retain(|name, _| self.work().join(name).exists());
        match manifest.aside.len() == held {
            true => Ok(()),
            false => self.save(&manifest, &mut |_, _| Ok(())),
        }
    }

    fn clear_files(&self, names: &[String]) -> Result<(), ProjectionError> {
        for name in names {
            let file = self.work().join(name);
            let same = match (old_name(name), read_page(&file)?) {
                (Some(hash_then), Ok(Some(bytes))) => hash(&bytes) == hash_then,
                _ => false,
            };
            if same {
                remove_if_there(&file)?;
            }
        }
        Ok(())
    }

    /// Removes what is at `path` if it still is the edit with this `text`,
    /// for when that edit is forgotten, whatever the manifest says of it. The
    /// next build writes the page again, if there should be one.
    pub fn forget(
        &self,
        path: &str,
        text: &str,
        watch: &mut Watch<'_>,
    ) -> Result<(), ProjectionError> {
        if is_page_path(path) {
            let manifest = self.manifest()?.0.unwrap_or_default();
            self.take(path, &|bytes| bytes == text.as_bytes(), &manifest, watch)?;
        }
        Ok(())
    }

    /// Removes the page at `path` if `is_it`. Whether nothing is there now.
    fn take(
        &self,
        path: &str,
        is_it: &dyn Fn(&[u8]) -> bool,
        manifest: &Manifest,
        watch: &mut Watch<'_>,
    ) -> Result<bool, ProjectionError> {
        let page = self.pages().join(path);
        let bytes = match read_page(&page)? {
            Ok(None) => return Ok(true),
            Ok(Some(bytes)) if is_it(&bytes) => bytes,
            _ => return Ok(false),
        };
        // as when it is replaced: moved, and looked at again there
        let aside = self.work().join(self.free_name(&bytes, manifest));
        watch(Step::Move, &page).map_err(at(&page))?;
        fs::rename(&page, &aside).map_err(at(&page))?;
        watch(Step::Compare, &aside).map_err(at(&aside))?;
        let same = matches!(read_page(&aside)?, Ok(Some(b)) if is_it(&b));
        if !same && fs::hard_link(&aside, &page).is_err() {
            return Ok(false); // both stay
        }
        remove_if_there(&aside)?;
        sync_dir(&self.work())?;
        page.parent().map_or(Ok(()), sync_dir)?;
        Ok(same)
    }

    /// Removes the pages about the records in `gone`, which were forgotten,
    /// with every copy of ours: moved aside, half written, or in the
    /// manifest. What somebody changed stays, and is named in the answer with
    /// every other file that [`Folder::left`] names. It can be stopped and
    /// repeated at any point.
    pub fn forget_records(
        &self,
        gone: &BTreeSet<AnyId>,
        watch: &mut Watch<'_>,
    ) -> Result<Vec<String>, ProjectionError> {
        if gone.is_empty() {
            return Ok(vec![]);
        }
        let mut left = BTreeSet::new();
        let (manifest, lost) = self.manifest()?;
        let mut manifest = manifest.unwrap_or_default();
        let before = manifest.clone();
        let is_gone = |b: &Base| b.record.is_some_and(|r| gone.contains(&r));
        let traces = Traces::of(gone);

        for (path, texts) in &before.pages {
            if !texts.iter().any(is_gone) {
                continue;
            }
            let ours = |bytes: &[u8]| texts.iter().any(|t| t.text.as_bytes() == bytes);
            if !self.take(path, &ours, &before, watch)? {
                left.insert(path.clone());
            }
            manifest.pages.remove(path);
        }
        for name in names(&self.work())? {
            let file = self.work().join(&name);
            if is_staged(&name) {
                // nobody is writing: what a stop left can be any page
                watch(Step::Tidy, &file).map_err(at(&file))?;
                remove_if_there(&file)?;
                continue;
            }
            // one that nothing explains can be about anything
            let its = before.aside.get(&name).is_none_or(|a| is_gone(&a.base));
            let Ok(Some(bytes)) = read_page(&file)? else {
                continue;
            };
            if !its && !traces.are_in(&name, &bytes) {
                continue;
            }
            if old_name(&name).is_some_and(|then| then == hash(&bytes)) {
                watch(Step::Tidy, &file).map_err(at(&file))?;
                remove_if_there(&file)?;
            } else {
                left.insert(format!("../{WORK}/{name}"));
            }
        }
        manifest.aside.retain(|_, a| !is_gone(&a.base));
        // last: until then it tells a repeat what to look for
        if lost {
            // nobody can say whose words a damaged one holds
            self.save_as(LOST, watch)?;
        } else if manifest != before {
            self.save(&manifest, watch)?;
        }
        left.extend(self.left(gone)?);
        Ok(left.into_iter().collect())
    }

    /// The files with words of one of `gone`, as far as the manifest says what
    /// is on a page of ours: also those of other pages, which name what they
    /// are linked to. A manifest that cannot be read is named itself. A build
    /// without those records, and [`Folder::clear`] after it, leave none but
    /// those the build had to leave as they were.
    pub fn showing(&self, gone: &BTreeSet<AnyId>) -> Result<Vec<String>, ProjectionError> {
        let (manifest, lost) = self.manifest()?;
        let manifest = manifest.unwrap_or_default();
        let shows = |b: &Base| b.sources.iter().any(|s| gone.contains(s));
        let pages = manifest.pages.into_iter();
        let pages = pages.filter(|(_, texts)| texts.iter().any(shows));
        let aside = manifest.aside.into_iter().filter(|(_, a)| shows(&a.base));
        let aside = aside.map(|(name, _)| format!("../{WORK}/{name}"));
        let lost = lost.then(|| format!("../{MANIFEST}"));
        Ok(pages.map(|(p, _)| p).chain(aside).chain(lost).collect())
    }

    /// The files that may still hold the words of one of `gone`: those that
    /// are not as Rikuri wrote them and have its ID in them or the end of it
    /// in their name or in a link, as its page or a link to it did, those that
    /// cannot be read, and what was moved aside and changed since if nothing
    /// says what it was. Folders somebody made among the pages are looked
    /// through too, hidden files and links are not.
    pub fn left(&self, gone: &BTreeSet<AnyId>) -> Result<Vec<String>, ProjectionError> {
        let mut left = vec![];
        if gone.is_empty() {
            return Ok(left);
        }
        let manifest = self.manifest()?.0.unwrap_or_default();
        let ours = |path: &str, bytes: &[u8]| {
            let mut texts = manifest.pages.get(path).into_iter().flatten();
            texts.any(|t| t.text.as_bytes() == bytes)
        };
        let traces = Traces::of(gone);
        let mut look = |shown: String, file: &Path, lost| -> Result<(), ProjectionError> {
            let may_hold = match read_page(file)? {
                // a name that is not text cannot be looked up again
                Ok(None) => shown.contains('\u{fffd}'),
                Ok(Some(bytes)) => !ours(&shown, &bytes) && (lost || traces.are_in(&shown, &bytes)),
                Err(_) => fs::symlink_metadata(file).is_ok_and(|m| m.is_file()),
            };
            left.extend(may_hold.then_some(shown));
            Ok(())
        };
        let mut folders = vec![String::new()];
        while let Some(folder) = folders.pop() {
            for name in names(&self.pages().join(&folder))? {
                let path = format!("{folder}{name}");
                let file = self.pages().join(&path);
                match fs::symlink_metadata(&file) {
                    Ok(meta) if meta.is_dir() => folders.push(format!("{path}/")),
                    _ => look(path, &file, false)?,
                }
            }
        }
        for name in names(&self.work())? {
            let file = self.work().join(&name);
            let lost = !manifest.aside.contains_key(&name) && !is_staged(&name);
            look(format!("../{WORK}/{name}"), &file, lost)?;
        }
        Ok(left)
    }

    /// Whether the words of a forgotten edit of the page about `record` may
    /// be in the folder now. With `kept`, its path and text, a file counts if
    /// it holds the text, or is that page and not as we wrote it. Without,
    /// also every file we cannot say anything about. Hidden files are not
    /// looked at.
    pub fn may_hold(
        &self,
        record: Option<AnyId>,
        kept: Option<(&str, &str)>,
    ) -> Result<bool, ProjectionError> {
        let manifest = self.manifest()?.0.unwrap_or_default();
        let holds = |found: Result<Option<Vec<u8>>, &str>, about: Option<bool>| match found {
            Ok(None) => false,
            // it cannot be read, so nobody can say
            Err(_) => true,
            Ok(Some(bytes)) => {
                let same = kept.map(|(_, text)| contains(&bytes, text.as_bytes()));
                about == Some(true) || same.unwrap_or(about.is_none())
            }
        };
        for name in names(&self.work())? {
            // one that nothing explains can be about anything
            let about = manifest.aside.get(&name).map(|a| a.base.record == record);
            let about = Some(about.unwrap_or(true));
            if !is_staged(&name) && holds(read_page(&self.work().join(&name))?, about) {
                return Ok(true);
            }
        }
        for path in self.files()? {
            let found = read_page(&self.pages().join(&path))?;
            let texts = manifest.pages.get(&path);
            let is_ours = |bytes: &[u8]| {
                let mut texts = texts.into_iter().flatten();
                texts.any(|t| t.text.as_bytes() == bytes)
            };
            if matches!(&found, Ok(Some(bytes)) if is_ours(bytes)) {
                continue;
            }
            let about = match kept {
                Some((place, _)) if place == path => Some(true),
                _ => texts.map(|t| t.iter().any(|t| t.record == record)),
            };
            if holds(found, about) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// The path of everything among the pages that is not hidden.
    fn files(&self) -> Result<Vec<String>, ProjectionError> {
        let mut files = Vec::new();
        for name in names(&self.pages())? {
            if !FOLDERS.contains(&name.as_str()) {
                files.push(name);
            }
        }
        for folder in FOLDERS {
            let names = names(&self.pages().join(folder))?;
            files.extend(names.into_iter().map(|name| format!("{folder}/{name}")));
        }
        Ok(files)
    }

    /// Writes down what a page moved aside shows, before it goes: that only
    /// the newer text can be at its place now, which is what an edit there is
    /// an edit of.
    fn settle(
        &self,
        manifest: &mut Manifest,
        watch: &mut Watch<'_>,
    ) -> Result<(), ProjectionError> {
        let mut changed = false;
        for (name, aside) in manifest.aside.iter().filter(|(_, a)| !a.earlier) {
            let Some(texts) = manifest.pages.get_mut(&aside.path) else {
                continue;
            };
            if texts.len() > 1 && self.work().join(name).exists() {
                texts.drain(..texts.len() - 1);
                changed = true;
            }
        }
        match changed {
            true => self.save(manifest, watch),
            false => Ok(()),
        }
    }

    /// The manifest, if there is one; and whether there is one that cannot
    /// be believed.
    fn manifest(&self) -> Result<(Option<Manifest>, bool), ProjectionError> {
        let path = self.root.join(MANIFEST);
        let text = match fs::read(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok((None, false)),
            Err(e) => return Err(at(&path)(e)),
        };
        let read = serde_json::from_slice::<Manifest>(&text).ok();
        let sound = read.filter(Manifest::is_sound);
        let lost = sound.is_none();
        Ok((sound, lost))
    }

    fn save(&self, manifest: &Manifest, watch: &mut Watch<'_>) -> Result<(), ProjectionError> {
        let text = serde_json::to_vec(manifest)
            .map_err(io::Error::from)
            .map_err(at(&self.root.join(MANIFEST)))?;
        self.save_as(&text, watch)
    }

    fn save_as(&self, text: &[u8], watch: &mut Watch<'_>) -> Result<(), ProjectionError> {
        let path = self.root.join(MANIFEST);
        let temp = self.work().join(NEW_MANIFEST);
        own_dir(&self.work())?;
        remove_if_there(&temp)?;
        write_new(&temp, text)?;
        watch(Step::Save, &path).map_err(at(&path))?;
        fs::rename(&temp, &path).map_err(at(&path))?;
        sync_dir(&self.root)
    }

    /// Every place a page is, was or should be, and whatever else is there.
    /// Hidden files, such as an editor's own settings, are nobody's concern.
    fn look<'a>(
        &self,
        manifest: &Manifest,
        pages: &'a [Page],
    ) -> Result<(Vec<Place<'a>>, Vec<String>), ProjectionError> {
        let wanted: BTreeMap<&str, &Page> = pages.iter().map(|p| (p.path.as_str(), p)).collect();
        let paths: BTreeSet<&str> = manifest
            .pages
            .keys()
            .map(String::as_str)
            .chain(wanted.keys().copied())
            .collect();
        let mut unknown = self.files()?;
        unknown.retain(|path| !paths.contains(path.as_str()));
        let mut places = Vec::new();
        for path in &paths {
            let page = wanted.get(path).copied();
            let accepted = manifest.pages.get(*path).cloned().unwrap_or_default();
            let found = match read_page(&self.pages().join(path))? {
                Ok(None) => Found::Nothing,
                Err(reason) => Found::Blocked(reason.into()),
                Ok(Some(bytes)) => {
                    let ours = accepted.iter().find(|b| b.text.as_bytes() == bytes);
                    // the oldest: what is moved aside was settled before
                    match (ours, accepted.first()) {
                        _ if page.is_some_and(|p| p.text.as_bytes() == bytes) => Found::Current,
                        (Some(ours), _) => Found::Ours(ours.clone()),
                        (None, None) => Found::Blocked(NOT_OURS.into()),
                        (None, Some(base)) => match String::from_utf8(bytes) {
                            Ok(text) => Found::Edited {
                                text,
                                base: base.clone(),
                            },
                            Err(_) => Found::Blocked(NOT_TEXT.into()),
                        },
                    }
                }
            };
            places.push(Place {
                path: (*path).to_owned(),
                wanted: page,
                accepted,
                found,
            });
        }
        Ok((places, unknown))
    }

    /// Removes what earlier builds left in the work folder, and returns what
    /// has to stay. A page moved aside goes only if it still is what it was
    /// then; if an editor wrote to it since, that is one more edit to keep.
    fn tidy(
        &self,
        manifest: &Manifest,
        keep: &mut Keep<'_>,
        watch: &mut Watch<'_>,
        report: &mut Report,
    ) -> Result<BTreeMap<String, Aside>, ProjectionError> {
        let mut stays = BTreeMap::new();
        for name in names(&self.work())? {
            let file = self.work().join(&name);
            let was = manifest.aside.get(&name);
            let reason = if is_staged(&name) {
                None
            } else if let Some(hash_then) = old_name(&name) {
                match (read_page(&file)?, was) {
                    (Ok(None), _) => continue,
                    (Ok(Some(bytes)), _) if hash(&bytes) == hash_then => None,
                    (Ok(Some(bytes)), Some(aside)) => match String::from_utf8(bytes) {
                        Ok(text) => {
                            let edit = Edit {
                                path: &aside.path,
                                text: &text,
                                base: &aside.base,
                            };
                            let kept = keep(&edit);
                            report.kept += usize::from(kept.is_ok());
                            kept.err()
                        }
                        Err(_) => Some("it is not text".into()),
                    },
                    (Ok(Some(_)), None) => Some("nothing says which page it was".into()),
                    (Err(reason), _) => Some(reason.into()),
                }
            } else {
                Some("Rikuri did not make it".into())
            };
            match reason {
                None => {
                    watch(Step::Tidy, &file).map_err(at(&file))?;
                    fs::remove_file(&file).map_err(at(&file))?;
                }
                Some(why) => {
                    report.blocked.push(Blocked {
                        path: format!("../{WORK}/{name}"),
                        reason: format!("a file set aside could not be cleared: {why}"),
                    });
                    let was = was.cloned();
                    stays.extend(was.map(|a| (name, Aside { earlier: true, ..a })));
                }
            }
        }
        Ok(stays)
    }

    /// A name for a page moved aside that nothing has or will have: the hash
    /// of what it is now, and a number.
    fn free_name(&self, bytes: &[u8], after: &Manifest) -> String {
        let hash = hash(bytes);
        let mut n = 0_u32;
        loop {
            let name = format!("{OLD}{hash}-{n}");
            let taken = after.aside.contains_key(&name) || self.work().join(&name).exists();
            if !taken {
                return name;
            }
            n += 1;
        }
    }

    fn replace(&self, job: &Job<'_>, watch: &mut Watch<'_>) -> Result<Done, ProjectionError> {
        let page = self.pages().join(&job.path);
        let staged = self.work().join(NEW_PAGE);
        if let Some(wanted) = job.wanted {
            watch(Step::Stage, &staged).map_err(at(&staged))?;
            remove_if_there(&staged)?;
            write_new(&staged, wanted.text.as_bytes())?;
        }
        if let Some(there) = &job.there {
            let aside = self.work().join(&there.aside);
            watch(Step::Move, &page).map_err(at(&page))?;
            match fs::rename(&page, &aside) {
                // somebody took it away: nothing is there to lose
                Err(e) if e.kind() == ErrorKind::NotFound => {}
                Err(e) => return Err(at(&page)(e)),
                Ok(()) => {
                    watch(Step::Compare, &aside).map_err(at(&aside))?;
                    if fs::read(&aside).map_err(at(&aside))? != there.text.as_bytes() {
                        watch(Step::PutBack, &page).map_err(at(&page))?;
                        // if something is there by now both stay, and the
                        // one aside is kept at the next build
                        if fs::hard_link(&aside, &page).is_ok() {
                            fs::remove_file(&aside).map_err(at(&aside))?;
                        }
                        return Ok(Done::Raced("it was changed at this moment; build again"));
                    }
                }
            }
        }
        if job.wanted.is_some() {
            watch(Step::Publish, &page).map_err(at(&page))?;
            // unlike a rename, a link never replaces a file
            let published = fs::hard_link(&staged, &page);
            fs::remove_file(&staged).map_err(at(&staged))?;
            match published {
                Ok(()) => {}
                Err(e) if e.kind() == ErrorKind::AlreadyExists => {
                    return Ok(Done::Raced(
                        "a file appeared here at this moment; build again",
                    ));
                }
                Err(e) => return Err(at(&page)(e)),
            }
        }
        Ok(Done::Yes)
    }
}

const NOT_OURS: &str =
    "a file that Rikuri did not write, or no longer knows, is here; move it away";
const NOT_TEXT: &str = "it was changed into something that is not text; move it away";

const OLD: &str = "old-";
const NEW_PAGE: &str = "new-page";
const NEW_MANIFEST: &str = "new-manifest";
/// What a damaged manifest becomes when something is forgotten: still not one
/// that can be believed, and without a word.
const LOST: &[u8] = b"null";

/// Whether a page can be at `path`: in the folder, and not hidden.
fn is_page_path(path: &str) -> bool {
    let (folder, name) = path.split_once('/').unwrap_or(("", path));
    (folder.is_empty() || FOLDERS.contains(&folder))
        && name.ends_with(".md")
        && !name.starts_with('.')
        && !name.contains(['/', '\0'])
}

fn is_staged(name: &str) -> bool {
    name == NEW_PAGE || name == NEW_MANIFEST
}

/// The hash in the name of a page moved aside.
fn old_name(name: &str) -> Option<&str> {
    let (hash, n) = name.strip_prefix(OLD)?.split_once('-')?;
    let ours =
        hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()) && n.parse::<u32>().is_ok();
    ours.then_some(hash)
}

fn leave(
    report: &mut Report,
    after: &mut Manifest,
    path: String,
    reason: String,
    accepted: Vec<Base>,
) {
    if !accepted.is_empty() {
        after.pages.insert(path.clone(), accepted);
    }
    report.blocked.push(Blocked { path, reason });
}

fn contains(bytes: &[u8], text: &[u8]) -> bool {
    !text.is_empty() && bytes.windows(text.len()).any(|w| w == text)
}

/// What tells a page of one of some records, wherever it is.
struct Traces {
    /// Their IDs, as in the properties of a page.
    ids: HashSet<String>,
    /// How the name of a page's file ends.
    tags: HashSet<String>,
}

impl Traces {
    fn of(records: &BTreeSet<AnyId>) -> Traces {
        let ids: HashSet<String> = records.iter().map(AnyId::to_string).collect();
        let mut tags = HashSet::new();
        for (_, ulid) in ids.iter().filter_map(|id| id.split_once('_')) {
            tags.insert(Tags::short(ulid).to_owned());
            tags.insert(ulid.to_owned());
        }
        Traces { ids, tags }
    }

    fn are_in(&self, path: &str, bytes: &[u8]) -> bool {
        let word = |b: &u8| b.is_ascii_alphanumeric() || *b == b'_';
        let words = |bytes: &'_ [u8], is_it: &dyn Fn(&str) -> bool| {
            let mut words = bytes.split(|b| !word(b));
            words.any(|w| std::str::from_utf8(w).is_ok_and(is_it))
        };
        // a link names the page's file, with `%20` before the tag
        let is_tag = |w: &str| {
            let after_space = w.strip_prefix("20").unwrap_or(w);
            self.tags.contains(w) || self.tags.contains(after_space)
        };
        let name = path.rsplit('/').next().unwrap_or(path);
        words(name.as_bytes(), &is_tag) || words(bytes, &|w| self.ids.contains(w) || is_tag(w))
    }
}

fn hash(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_hex().to_string()
}

/// The file at `path`: none, its bytes, or why it cannot be a page.
fn read_page(path: &Path) -> Result<Result<Option<Vec<u8>>, &'static str>, ProjectionError> {
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Ok(None)),
        Err(e) => return Err(at(path)(e)),
    };
    if !meta.is_file() {
        return Ok(Err("a folder or a link is here; move it away"));
    }
    let mut bytes = Vec::new();
    let max = MAX_PAGE_BYTES as u64;
    let file = match File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == ErrorKind::PermissionDenied => {
            return Ok(Err("it cannot be read"));
        }
        Err(e) => return Err(at(path)(e)),
    };
    file.take(max + 1)
        .read_to_end(&mut bytes)
        .map_err(at(path))?;
    match bytes.len() > MAX_PAGE_BYTES {
        true => Ok(Err("it is too large to keep; move it away")),
        false => Ok(Ok(Some(bytes))),
    }
}

/// The names in `dir` that are not hidden, sorted; none if it is not there.
fn names(dir: &Path) -> Result<Vec<String>, ProjectionError> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(at(dir)(e)),
    };
    let mut names = Vec::new();
    for entry in entries {
        let name = entry.map_err(at(dir))?.file_name();
        let name = name.to_string_lossy();
        if !name.starts_with('.') {
            names.push(name.into_owned());
        }
    }
    names.sort();
    Ok(names)
}

/// Makes `dir` for the owner alone, or refuses what is there if it is a link
/// to somewhere else.
fn own_dir(dir: &Path) -> Result<(), ProjectionError> {
    match fs::symlink_metadata(dir) {
        Ok(meta) if meta.is_dir() => Ok(()),
        Ok(_) => Err(at(dir)(io::Error::new(
            ErrorKind::NotADirectory,
            "this must be a folder, not a file or a link",
        ))),
        Err(e) if e.kind() == ErrorKind::NotFound => {
            let mut builder = fs::DirBuilder::new();
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                builder.mode(0o700);
            }
            builder.create(dir).map_err(at(dir))?;
            dir.parent().map_or(Ok(()), sync_dir)
        }
        Err(e) => Err(at(dir)(e)),
    }
}

fn sync_dir(dir: &Path) -> Result<(), ProjectionError> {
    File::open(dir).and_then(|d| d.sync_all()).map_err(at(dir))
}

fn remove_if_there(path: &Path) -> Result<(), ProjectionError> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != ErrorKind::NotFound => Err(at(path)(e)),
        _ => Ok(()),
    }
}

/// Writes a file that must not exist yet, synced: after a power loss an empty
/// page would look like an edit.
fn write_new(path: &Path, bytes: &[u8]) -> Result<(), ProjectionError> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path).map_err(at(path))?;
    file.write_all(bytes)
        .and_then(|()| file.sync_all())
        .map_err(at(path))
}
