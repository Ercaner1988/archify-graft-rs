use archify_ir::{DeltaDiagram, DiffStatus};
use graft_model::CodeGraph;
use graft_parser::CodeExtractor;
use serde::Serialize;
use std::collections::BTreeMap;

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

const MAX_FILES: usize = 20_000;
const MAX_TREE_LISTING_BYTES: usize = 64 * 1024 * 1024;
const MAX_BLOB_BYTES: u64 = 8 * 1024 * 1024;
const MAX_TOTAL_BYTES: u64 = 128 * 1024 * 1024;
static TEMP_ID: AtomicU64 = AtomicU64::new(0);

#[derive(Serialize)]
pub(super) struct Report {
    sema: &'static str,
    uretici: Producer,
    base: Revision,
    head: Revision,
    mimari: Counts,
    baglantilar: Counts,
    hedefler: GoalDelta,
    delil: Evidence,
}
#[derive(Serialize)]
struct Producer {
    surum: &'static str,
    profil: &'static str,
}
#[derive(Serialize)]
struct Revision {
    commit: String,
    agac: String,
}
#[derive(Serialize)]
struct Counts {
    eklenen: usize,
    silinen: usize,
    degisen: usize,
}
#[derive(Serialize)]
struct GoalDelta {
    durum: String,
    degisiklikler: Vec<GoalChange>,
}
#[derive(Serialize)]
struct GoalChange {
    id: String,
    ad: String,
    once: Option<String>,
    sonra: Option<String>,
}
#[derive(Serialize)]
struct Evidence {
    #[serde(skip_serializing_if = "Option::is_none")]
    diyagram: Option<DeltaDiagram>,
    base_kaynaklar: Vec<String>,
    head_kaynaklar: Vec<String>,
    base_dislanan: usize,
    head_dislanan: usize,
    limitler: Limits,
}
#[derive(Serialize)]
struct Limits {
    dosya_siniri: usize,
    blob_bayt: u64,
    toplam_bayt: u64,
    agac_listesi_bayt: usize,
}
type GoalMap = BTreeMap<String, (String, String)>;

struct Snapshot {
    graph: CodeGraph,
    sources: Vec<String>,
    excluded: usize,
    goals: Option<GoalMap>,
    goal_status: String,
}
struct TempDir(PathBuf);
impl Drop for TempDir {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_dir_all(&self.0) {
            eprintln!("temporary snapshot cleanup failed: {error}");
        }
    }
}

pub fn compare(repo: &Path, base: &str, head: &str) -> anyhow::Result<Report> {
    verify_repo_root(repo)?;
    let base_rev = resolve_revision(repo, base)?;
    let head_rev = resolve_revision(repo, head)?;
    let c = compute_common(repo, &base_rev, &head_rev)?;
    let goal_changes = match (&c.before.goals, &c.after.goals) {
        (Some(before), Some(after)) => goal_changes(before, after),
        _ => Vec::new(),
    };

    Ok(Report {
        sema: "archify-delta/1",
        uretici: Producer {
            surum: env!("CARGO_PKG_VERSION"),
            profil: "graft-parser-snapshot/1",
        },
        base: Revision {
            commit: base_rev,
            agac: c.base_tree,
        },
        head: Revision {
            commit: head_rev,
            agac: c.head_tree,
        },
        mimari: c.architecture,
        baglantilar: c.connections,
        hedefler: GoalDelta {
            durum: format!("base:{};head:{}", c.before.goal_status, c.after.goal_status),
            degisiklikler: goal_changes,
        },
        delil: Evidence {
            diyagram: Some(c.diagram),
            base_kaynaklar: c.before.sources,
            head_kaynaklar: c.after.sources,
            base_dislanan: c.before.excluded,
            head_dislanan: c.after.excluded,
            limitler: limits(),
        },
    })
}

/// Publish a deterministic evidence packet (`archify-yenilik/1`) between two
/// ancestor commits. Unlike `compare`, revisions must be full canonical commit
/// OIDs, `base` must differ from and be an ancestor of `head`, no diagram is
/// emitted, and a present-but-unreadable goal board fails closed instead of
/// being reported. Absence of a board stays as "comparison could not be performed".
pub fn yenilik(repo: &Path, base: &str, head: &str) -> anyhow::Result<Report> {
    verify_repo_root(repo)?;
    let base_rev = resolve_full_oid(repo, base)?;
    let head_rev = resolve_full_oid(repo, head)?;
    anyhow::ensure!(base_rev != head_rev, "base and head must differ");
    ensure_ancestor(repo, &base_rev, &head_rev)?;
    let c = compute_common(repo, &base_rev, &head_rev)?;

    let goal_changes = yenilik_goal_changes(&c.before, &c.after)?;

    Ok(Report {
        sema: "archify-yenilik/1",
        uretici: Producer {
            surum: env!("CARGO_PKG_VERSION"),
            profil: "graft-parser-snapshot/1",
        },
        base: Revision {
            commit: base_rev,
            agac: c.base_tree,
        },
        head: Revision {
            commit: head_rev,
            agac: c.head_tree,
        },
        mimari: c.architecture,
        baglantilar: c.connections,
        hedefler: GoalDelta {
            durum: format!("base:{};head:{}", c.before.goal_status, c.after.goal_status),
            degisiklikler: goal_changes,
        },
        delil: Evidence {
            diyagram: None,
            base_kaynaklar: c.before.sources,
            head_kaynaklar: c.after.sources,
            base_dislanan: c.before.excluded,
            head_dislanan: c.after.excluded,
            limitler: limits(),
        },
    })
}

/// Full canonical commit OID: 40 or 64 lowercase hex digits that resolve to
/// exactly the same commit id. Git object ids are ASCII hex, so ASCII checks
/// are the faithful identity test here.
fn resolve_full_oid(repo: &Path, revision: &str) -> anyhow::Result<String> {
    anyhow::ensure!(
        revision.len() == 40 || revision.len() == 64,
        "revision must be a full 40/64 character commit OID"
    );
    anyhow::ensure!(
        revision.bytes().all(|b| b.is_ascii_hexdigit()),
        "revision must be hexadecimal"
    );
    anyhow::ensure!(
        revision.bytes().all(|b| !b.is_ascii_uppercase()),
        "revision must be canonical lowercase OID"
    );
    let resolved = resolve_revision(repo, revision)?;
    anyhow::ensure!(
        resolved == revision,
        "revision is not the canonical commit OID"
    );
    Ok(resolved)
}

fn ensure_ancestor(repo: &Path, base: &str, head: &str) -> anyhow::Result<()> {
    let out = run_git(repo, &["merge-base", "--is-ancestor", base, head])?;
    anyhow::ensure!(out.status.success(), "base is not an ancestor of head");
    Ok(())
}

/// Goal handling for the evidence packet: a missing board is reported as
/// "comparison not performed"; a board present but corrupt, unreadable or of
/// unknown schema/status fails closed so no packet is published.
fn yenilik_goal_changes(before: &Snapshot, after: &Snapshot) -> anyhow::Result<Vec<GoalChange>> {
    // Invalid states are checked first: a side that is present but corrupt,
    // unreadable or of unknown schema/status must fail closed even when the
    // other side has no board at all.
    let invalid = |s: &Snapshot| s.goals.is_none() && s.goal_status != "yok";
    if invalid(before) || invalid(after) {
        anyhow::bail!(
            "goal board unreadable (base:{};head:{})",
            before.goal_status,
            after.goal_status
        );
    }
    if before.goal_status == "yok" || after.goal_status == "yok" {
        return Ok(Vec::new());
    }
    match (&before.goals, &after.goals) {
        (Some(before), Some(after)) => Ok(goal_changes(before, after)),
        _ => anyhow::bail!(
            "goal board unreadable (base:{};head:{})",
            before.goal_status,
            after.goal_status
        ),
    }
}

struct Computed {
    base_tree: String,
    head_tree: String,
    diagram: DeltaDiagram,
    architecture: Counts,
    connections: Counts,
    before: Snapshot,
    after: Snapshot,
}

fn compute_common(repo: &Path, base_rev: &str, head_rev: &str) -> anyhow::Result<Computed> {
    let base_tree = tree_of(repo, base_rev)?;
    let head_tree = tree_of(repo, head_rev)?;
    let before = snapshot(repo, base_rev, "base")?;
    let after = snapshot(repo, head_rev, "head")?;
    let mut diagram = archify_delta::DeltaEngine::compute_snapshot_delta(
        &before.graph,
        &after.graph,
        "Git delta",
        "tr",
    );
    diagram
        .components
        .sort_by(|a, b| a.component.id.cmp(&b.component.id));
    diagram.connections.sort_by(|a, b| {
        (&a.connection.from, &a.connection.to).cmp(&(&b.connection.from, &b.connection.to))
    });
    let (architecture, connections) = count_diagram(&diagram);
    Ok(Computed {
        base_tree,
        head_tree,
        diagram,
        architecture,
        connections,
        before,
        after,
    })
}

fn tree_of(repo: &Path, rev: &str) -> anyhow::Result<String> {
    git(
        repo,
        &[
            "rev-parse",
            "--verify",
            "--end-of-options",
            &format!("{}^{{tree}}", rev),
        ],
    )
}

fn count_diagram(diagram: &DeltaDiagram) -> (Counts, Counts) {
    let mut architecture = Counts {
        eklenen: 0,
        silinen: 0,
        degisen: 0,
    };
    for c in &diagram.components {
        count(&mut architecture, c.status);
    }
    let mut connections = Counts {
        eklenen: 0,
        silinen: 0,
        degisen: 0,
    };
    for c in &diagram.connections {
        count(&mut connections, c.status);
    }
    (architecture, connections)
}

fn limits() -> Limits {
    Limits {
        dosya_siniri: MAX_FILES,
        blob_bayt: MAX_BLOB_BYTES,
        toplam_bayt: MAX_TOTAL_BYTES,
        agac_listesi_bayt: MAX_TREE_LISTING_BYTES,
    }
}

fn count(counts: &mut Counts, status: DiffStatus) {
    match status {
        DiffStatus::Added => counts.eklenen += 1,
        DiffStatus::Removed => counts.silinen += 1,
        DiffStatus::Modified => counts.degisen += 1,
        DiffStatus::Unchanged => {}
    }
}
fn verify_repo_root(repo: &Path) -> anyhow::Result<()> {
    let selected = fs::canonicalize(repo)?;
    let top = git(repo, &["rev-parse", "--show-toplevel"])?;
    let actual = fs::canonicalize(top)?;
    anyhow::ensure!(
        actual == selected,
        "selected path is not the Git repository top-level"
    );
    Ok(())
}
fn resolve_revision(repo: &Path, revision: &str) -> anyhow::Result<String> {
    anyhow::ensure!(
        !revision.is_empty() && !revision.starts_with('-'),
        "invalid revision"
    );
    let result = git(
        repo,
        &[
            "rev-parse",
            "--verify",
            "--end-of-options",
            &format!("{}^{{commit}}", revision),
        ],
    )?;
    anyhow::ensure!(
        result.len() == 40 || result.len() == 64,
        "Git returned invalid commit id"
    );
    anyhow::ensure!(
        result.bytes().all(|b| b.is_ascii_hexdigit()),
        "Git returned invalid commit id"
    );
    Ok(result)
}
fn git(repo: &Path, args: &[&str]) -> anyhow::Result<String> {
    let out = run_git(repo, args)?;
    anyhow::ensure!(
        out.status.success(),
        "git command failed: {}",
        String::from_utf8_lossy(&out.stderr).trim()
    );
    let text = String::from_utf8(out.stdout)?;
    let satir = text.strip_suffix(char::from(10)).unwrap_or(&text);
    #[cfg(windows)]
    let satir = satir.strip_suffix(char::from(13)).unwrap_or(satir);
    Ok(satir.to_owned())
}
fn git_command(repo: &Path) -> Command {
    let mut command = Command::new("git");
    command
        .arg("-C")
        .arg(repo)
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_NO_REPLACE_OBJECTS", "1")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_COMMON_DIR")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_CEILING_DIRECTORIES")
        .env_remove("GIT_DISCOVERY_ACROSS_FILESYSTEM");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    command
}
fn run_git(repo: &Path, args: &[&str]) -> anyhow::Result<Output> {
    let mut command = git_command(repo);
    command.args(args);
    Ok(command.output()?)
}
/// Read no more than the budget plus one distinguishing byte. Git diagnostics
/// stream to stderr; no second pipe can block the listing reader.
fn ls_tree_bounded(repo: &Path, commit: &str, limit: usize) -> anyhow::Result<Vec<u8>> {
    let mut child = git_command(repo)
        .args(["ls-tree", "-rtz", "--full-tree", commit])
        .stdout(Stdio::piped())
        .spawn()?;
    let mut buf = Vec::new();
    let read = (|| -> std::io::Result<()> {
        let mut stdout = child
            .stdout
            .take()
            .ok_or_else(|| std::io::Error::other("ls-tree stdout unavailable"))?;
        stdout.by_ref().take(limit as u64).read_to_end(&mut buf)?;
        if buf.len() == limit && stdout.read(&mut [0])? != 0 {
            return Err(std::io::Error::other("tree listing exceeds byte budget"));
        }
        Ok(())
    })();
    if read.is_err() {
        if let Err(error) = child.kill() {
            if !matches!(child.try_wait(), Ok(Some(_))) {
                eprintln!("ls-tree sonlandırılamadı: {error}");
            }
        }
    }
    let status = child.wait()?;
    read?;
    anyhow::ensure!(status.success(), "git ls-tree failed: {status}");
    Ok(buf)
}

/// Create the private snapshot root. On Unix the directory is created with mode
/// 0700 so a foreign snapshot is never world/sibling readable.
fn create_private_dir(path: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        let mut builder = fs::DirBuilder::new();
        builder.mode(0o700);
        builder.create(path)
    }
    #[cfg(not(unix))]
    {
        fs::create_dir(path)
    }
}

struct BlobAkisi {
    cocuk: std::process::Child,
    girdi: Option<std::process::ChildStdin>,
    cikti: BufReader<std::process::ChildStdout>,
}

impl BlobAkisi {
    fn ac(repo: &Path) -> anyhow::Result<Self> {
        let mut command = Command::new("git");
        command
            .arg("-C")
            .arg(repo)
            .args(["cat-file", "--batch"])
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .env_remove("GIT_COMMON_DIR")
            .env_remove("GIT_INDEX_FILE")
            .env_remove("GIT_CEILING_DIRECTORIES")
            .env_remove("GIT_DISCOVERY_ACROSS_FILESYSTEM")
            .env("GIT_NO_LAZY_FETCH", "1")
            .env("GIT_NO_REPLACE_OBJECTS", "1")
            .env("GIT_OPTIONAL_LOCKS", "0")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x08000000);
        }
        let mut cocuk = command.spawn()?;
        let girdi = cocuk
            .stdin
            .take()
            .ok_or_else(|| anyhow::anyhow!("cat-file girdisi açılamadı"))?;
        let cikti = BufReader::new(
            cocuk
                .stdout
                .take()
                .ok_or_else(|| anyhow::anyhow!("cat-file çıktısı açılamadı"))?,
        );
        Ok(Self {
            cocuk,
            girdi: Some(girdi),
            cikti,
        })
    }

    /// Tek blob ister: başlık, tam gövde ve satır sonunu doğrular.
    fn al(&mut self, oid: &str, yol: &str) -> anyhow::Result<Vec<u8>> {
        let girdi = self
            .girdi
            .as_mut()
            .ok_or_else(|| anyhow::anyhow!("cat-file akışı kapalı: {yol}"))?;
        writeln!(girdi, "{oid}")?;
        girdi.flush()?;
        let mut baslik = String::new();
        anyhow::ensure!(
            self.cikti.read_line(&mut baslik)? > 0,
            "cat-file yanıtı erken bitti: {yol}"
        );
        let mut alanlar = baslik.split_whitespace();
        let yanit_oid = alanlar.next().unwrap_or("");
        let tur = alanlar.next().unwrap_or("");
        let boyut = alanlar
            .next()
            .and_then(|x| x.parse::<u64>().ok())
            .ok_or_else(|| anyhow::anyhow!("cat-file başlığı okunamadı: {yol}"))?;
        // Git nesne kimliği = ASCII hex protokol alanı.
        anyhow::ensure!(
            tur == "blob" && yanit_oid.eq_ignore_ascii_case(oid),
            "cat-file kimliği veya türü uyuşmadı: {yol}"
        );
        anyhow::ensure!(boyut <= MAX_BLOB_BYTES, "blob exceeds size budget: {yol}");
        let mut govde = vec![0u8; usize::try_from(boyut)?];
        self.cikti.read_exact(&mut govde)?;
        let mut son = [0u8; 1];
        self.cikti.read_exact(&mut son)?;
        anyhow::ensure!(son[0] == b'\n', "cat-file satır sonu yok: {yol}");
        Ok(govde)
    }

    fn bitir(mut self) -> anyhow::Result<()> {
        drop(self.girdi.take());
        let durum = self.cocuk.wait()?;
        anyhow::ensure!(durum.success(), "cat-file süreci başarısız: {durum}");
        Ok(())
    }
}

impl Drop for BlobAkisi {
    fn drop(&mut self) {
        drop(self.girdi.take());
        if let Err(error) = self.cocuk.kill() {
            if !matches!(self.cocuk.try_wait(), Ok(Some(_))) {
                eprintln!("cat-file sonlandırılamadı: {error}");
            }
        }
        if let Err(error) = self.cocuk.wait() {
            eprintln!("cat-file çıkışı doğrulanamadı: {error}");
        }
    }
}

fn snapshot(repo: &Path, commit: &str, label: &str) -> anyhow::Result<Snapshot> {
    let id = TEMP_ID.fetch_add(1, Ordering::Relaxed);
    let root =
        std::env::temp_dir().join(format!("archify-delta-{}-{label}-{id}", std::process::id()));
    create_private_dir(&root)?;
    let guard = TempDir(root.clone());
    let listing = ls_tree_bounded(repo, commit, MAX_TREE_LISTING_BYTES)?;
    let mut records = Vec::new();
    let mut excluded = 0;
    let mut hedefler_regular = false;
    let mut hedefler_unusable = false;
    let mut legacy_unusable = false;
    for entry in listing.split(|b| *b == 0).filter(|b| !b.is_empty()) {
        let Some(tab) = entry.iter().position(|b| *b == b'\t') else {
            anyhow::bail!("malformed ls-tree entry");
        };
        let meta = std::str::from_utf8(&entry[..tab])?;
        let path_bytes = &entry[tab + 1..];
        let mut fields = meta.split_whitespace();
        let mode = fields.next().unwrap_or("");
        let kind = fields.next().unwrap_or("");
        let oid = fields.next().unwrap_or("");
        let Ok(path_text) = std::str::from_utf8(path_bytes) else {
            excluded += 1;
            continue;
        };
        let rel = Path::new(path_text);
        let regular_blob = kind == "blob" && (mode == "100644" || mode == "100755");
        if board_path(rel) {
            let is_hedefler = matches!(
                rel.file_name().and_then(|s| s.to_str()),
                Some("hedefler.json")
            );
            if is_hedefler {
                if regular_blob {
                    hedefler_regular = true;
                } else {
                    hedefler_unusable = true;
                }
            } else if !regular_blob {
                legacy_unusable = true;
            }
        }
        // Trees are listed to detect a directory at a reserved board path;
        // ordinary directory entries were never part of the exclusion count.
        if kind == "tree" {
            continue;
        }
        if !regular_blob {
            excluded += 1;
            continue;
        }
        if forbidden_path(rel) || !safe_path(rel) || !indexable(rel) {
            excluded += 1;
            continue;
        }
        records.push((path_text.to_owned(), oid.to_owned()));
    }
    records.sort_by(|a, b| a.0.cmp(&b.0));
    let mut aliases = std::collections::BTreeSet::new();
    for (path, _) in &records {
        let key = path
            .chars()
            .flat_map(char::to_lowercase)
            .collect::<String>();
        anyhow::ensure!(aliases.insert(key), "case-colliding snapshot paths");
    }
    anyhow::ensure!(records.len() <= MAX_FILES, "snapshot exceeds file budget");
    let mut total = 0u64;
    let mut source_paths = Vec::new();
    let mut blobs = BlobAkisi::ac(repo)?;
    for (path, oid) in &records {
        let govde = blobs.al(oid, path)?;
        total = total
            .checked_add(govde.len() as u64)
            .ok_or_else(|| anyhow::anyhow!("snapshot size overflow"))?;
        anyhow::ensure!(
            total <= MAX_TOTAL_BYTES,
            "snapshot exceeds total size budget"
        );
        let destination = root.join(Path::new(path));
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&destination)?;
        file.write_all(&govde)?;
        if is_source(Path::new(path)) {
            source_paths.push(path.clone());
        }
    }
    blobs.bitir()?;
    let (mut graph, _) = CodeExtractor::index_snapshot_with_hashes(&root)?;
    graph
        .nodes
        .sort_by(|a, b| (&a.path, &a.name, &a.id).cmp(&(&b.path, &b.name, &b.id)));
    graph.edges.sort_by(|a, b| {
        (&a.source, &a.target, format!("{:?}", a.relation)).cmp(&(
            &b.source,
            &b.target,
            format!("{:?}", b.relation),
        ))
    });
    graph.rebuild_index();
    // An unusable primary never falls through to the legacy board.
    let (goals, goal_status) = if hedefler_unusable || (!hedefler_regular && legacy_unusable) {
        (None, "okunamadi".to_owned())
    } else {
        read_goals(&root)
    };
    drop(guard);
    Ok(Snapshot {
        graph,
        sources: source_paths,
        excluded,
        goals,
        goal_status,
    })
}
/// Identity/secret files are excluded before any blob is requested, in both
/// delta and yenilik modes. Matching is case-insensitive to mirror Windows
/// filesystems; the patterns are ASCII, so ASCII folding is the faithful
/// external behaviour here.
/// A board file path: `.harness/hedefler.json` or `.harness/feature-list.json`
/// at the repository root. Mirrors the names `indexable` recognises.
fn board_path(path: &Path) -> bool {
    path.parent() == Some(Path::new(".harness"))
        && matches!(
            path.file_name().and_then(|s| s.to_str()),
            Some("hedefler.json") | Some("feature-list.json")
        )
}
fn forbidden_path(path: &Path) -> bool {
    let parts: Vec<String> = path
        .components()
        .filter_map(|c| match c {
            Component::Normal(name) => Some(name.to_string_lossy().to_ascii_lowercase()),
            _ => None,
        })
        .collect();
    if parts.iter().any(|part| {
        part == ".env"
            || part == "auth.json"
            || part == "apiler.md"
            || part.contains("token")
            || part.contains("oauth")
    }) {
        return true;
    }
    // `.codex/config.toml` as a trailing two-component suffix.
    let n = parts.len();
    n >= 2 && parts[n - 2] == ".codex" && parts[n - 1] == "config.toml"
}
fn safe_path(path: &Path) -> bool {
    if path.as_os_str().to_string_lossy().contains(':') {
        return false;
    }
    path.components().all(|component| {
        let Component::Normal(name) = component else {
            return false;
        };
        let Some(name) = name.to_str() else {
            return false;
        };
        if name.is_empty() || name.ends_with(['.', ' ']) {
            return false;
        }
        let stem = name
            .split('.')
            .next()
            .unwrap_or("")
            .trim_end_matches(['.', ' ']);
        // Aygıt adı Windows protokolünde ASCII; üst simge rakamlar değişmez.
        let upper = stem.to_ascii_uppercase();
        !matches!(
            upper.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
        ) && !(upper
            .strip_prefix("COM")
            .or_else(|| upper.strip_prefix("LPT"))
            .is_some_and(|suffix| {
                matches!(
                    suffix,
                    "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                )
            }))
    })
}
fn indexable(path: &Path) -> bool {
    let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
    if name == "Cargo.toml" || name.eq_ignore_ascii_case("SKILL.md") {
        return true;
    }
    matches!(
        path.extension().and_then(|s| s.to_str()),
        Some(
            "rs" | "ts"
                | "tsx"
                | "js"
                | "jsx"
                | "mjs"
                | "cjs"
                | "mts"
                | "cts"
                | "py"
                | "go"
                | "java"
                | "c"
                | "cpp"
                | "h"
                | "hpp"
                | "docx"
                | "pdf"
                | "ris"
                | "csl"
                | "sqlite"
        )
    ) || matches!(name, "hedefler.json" | "feature-list.json")
        && path.parent().is_some_and(|p| p == Path::new(".harness"))
}
fn is_source(path: &Path) -> bool {
    matches!(
        path.extension().and_then(|s| s.to_str()),
        Some(
            "rs" | "ts"
                | "tsx"
                | "js"
                | "jsx"
                | "mjs"
                | "cjs"
                | "mts"
                | "cts"
                | "py"
                | "go"
                | "java"
                | "c"
                | "cpp"
                | "h"
                | "hpp"
        )
    ) || path.file_name().is_some_and(|n| n == "Cargo.toml")
}
fn goal_changes(before: &GoalMap, after: &GoalMap) -> Vec<GoalChange> {
    let ids: std::collections::BTreeSet<_> = before.keys().chain(after.keys()).cloned().collect();
    ids.into_iter()
        .filter_map(|id| {
            let old = before.get(&id);
            let new = after.get(&id);
            if old == new {
                return None;
            }
            Some(GoalChange {
                id,
                ad: new.or(old)?.0.clone(),
                once: old.map(|g| g.1.clone()),
                sonra: new.map(|g| g.1.clone()),
            })
        })
        .collect()
}

fn read_goals(root: &Path) -> (Option<GoalMap>, String) {
    let board = match archify_hedef::Tahta::oku(root) {
        Ok(board) => board,
        Err(archify_hedef::Hata::BeyanYok { .. }) => return (None, "yok".into()),
        Err(archify_hedef::Hata::Okunamadi { .. }) => return (None, "okunamadi".into()),
        Err(_) => return (None, "bozuk".into()),
    };
    use archify_hedef::Kaynak;
    let source_status = match board.kaynak.as_ref() {
        Some(Kaynak::OrtakSema(_))
            if board.sema.as_deref() == Some(archify_hedef::SEMA_ETIKETI) =>
        {
            "ortak-sema"
        }
        Some(Kaynak::Ceviri(_))
            if board.sema.is_none()
                || board.sema.as_deref() == Some(archify_hedef::SEMA_ETIKETI) =>
        {
            "cevirici-eski-sema"
        }
        _ => return (None, "sema-bilinmiyor".into()),
    };
    if !board.sema_gecerli() {
        return (None, "sema-bilinmiyor".into());
    }
    let mut goals = BTreeMap::new();
    for goal in board.hedefler {
        if goal.durum == archify_hedef::Durum::Bilinmiyor {
            return (None, "durum-bilinmiyor".into());
        }
        let id = goal.id;
        if goals
            .insert(
                id,
                (
                    goal.ad,
                    goal.ham_durum.unwrap_or_else(|| "bilinmiyor".into()),
                ),
            )
            .is_some()
        {
            return (None, "yinelenen-id".into());
        }
    }
    let status = if goals.is_empty() {
        format!("gecerli-bos-{source_status}")
    } else {
        source_status.to_string()
    };
    (Some(goals), status)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    struct Repo(PathBuf);
    impl Drop for Repo {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn run(repo: &Path, args: &[&str]) {
        let out = run_git(repo, args).expect("git should start");
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    fn commit(repo: &Path) {
        run(repo, &["add", "-A"]);
        run(
            repo,
            &[
                "-c",
                "user.name=Delta Test",
                "-c",
                "user.email=delta@example.invalid",
                "-c",
                "commit.gpgsign=false",
                "commit",
                "--quiet",
                "--allow-empty",
                "-m",
                "fixture",
            ],
        );
    }
    fn unique(tag: &str) -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("yenilik-{tag}-{}-{nonce}", std::process::id()))
    }

    #[test]
    fn yenilik_is_deterministic_and_has_no_diagram() {
        let repo = unique("determinism");
        fs::create_dir(&repo).unwrap();
        let _guard = Repo(repo.clone());
        run(&repo, &["init", "--quiet"]);
        fs::create_dir_all(repo.join("src")).unwrap();
        fs::write(repo.join("src/a.rs"), "pub fn alpha() {}\n").unwrap();
        commit(&repo);
        let base = git(&repo, &["rev-parse", "HEAD"]).unwrap();
        fs::write(repo.join("src/b.rs"), "pub fn beta() {}\n").unwrap();
        commit(&repo);
        let head = git(&repo, &["rev-parse", "HEAD"]).unwrap();

        let first = serde_json::to_string(&yenilik(&repo, &base, &head).unwrap()).unwrap();
        let second = serde_json::to_string(&yenilik(&repo, &base, &head).unwrap()).unwrap();
        assert_eq!(first, second);
        assert!(first.contains("archify-yenilik/1"));
        assert!(first.contains("commit"));
        assert!(first.contains("agac"));
        assert!(!first.contains("diyagram"));
        assert!(first.contains("src/b.rs"));
    }

    #[test]
    fn yenilik_rejects_bad_ranges_and_non_canonical_oids() {
        let repo = unique("range");
        fs::create_dir(&repo).unwrap();
        let _guard = Repo(repo.clone());
        run(&repo, &["init", "--quiet"]);
        fs::write(repo.join("a.rs"), "pub fn alpha() {}\n").unwrap();
        commit(&repo);
        let first = git(&repo, &["rev-parse", "HEAD"]).unwrap();
        fs::write(repo.join("b.rs"), "pub fn beta() {}\n").unwrap();
        commit(&repo);
        let second = git(&repo, &["rev-parse", "HEAD"]).unwrap();

        assert!(yenilik(&repo, &first, &first).is_err());
        assert!(yenilik(&repo, &second, &first).is_err());
        let short = first[..12].to_string();
        assert!(yenilik(&repo, &short, &second).is_err());
        let upper = first.to_uppercase();
        assert!(yenilik(&repo, &upper, &second).is_err());
        assert!(yenilik(&repo, "HEAD", &second).is_err());
        assert!(yenilik(&repo, &first, &second).is_ok());
    }

    #[test]
    fn forbidden_identity_files_are_excluded_without_reading_blobs() {
        let repo = unique("forbidden");
        fs::create_dir(&repo).unwrap();
        let _guard = Repo(repo.clone());
        run(&repo, &["init", "--quiet"]);
        fs::create_dir_all(repo.join("src")).unwrap();
        fs::create_dir_all(repo.join(".codex")).unwrap();
        fs::create_dir_all(repo.join("oauth")).unwrap();
        fs::write(repo.join("src/keep.rs"), "pub fn keep() {}\n").unwrap();
        fs::write(repo.join(".env"), "DUMMY=1\n").unwrap();
        fs::write(repo.join("auth.json"), "{}").unwrap();
        fs::write(repo.join("APIler.md"), "dummy\n").unwrap();
        fs::write(repo.join("my_token_file.rs"), "pub fn t() {}\n").unwrap();
        fs::write(repo.join(".codex/config.toml"), "x = 1\n").unwrap();
        fs::write(repo.join("oauth/data.rs"), "pub fn d() {}\n").unwrap();
        commit(&repo);
        let base = git(&repo, &["rev-parse", "HEAD"]).unwrap();
        fs::write(repo.join("src/keep.rs"), "pub fn keep() { /* v2 */ }\n").unwrap();
        commit(&repo);
        let head = git(&repo, &["rev-parse", "HEAD"]).unwrap();

        let yen = yenilik(&repo, &base, &head).unwrap();
        let mut all: Vec<String> = yen.delil.base_kaynaklar.clone();
        all.extend(yen.delil.head_kaynaklar.clone());
        assert!(all.iter().any(|p| p.ends_with("src/keep.rs")));
        for path in &all {
            let lower = path.to_ascii_lowercase();
            assert!(!lower.contains("token"), "{path}");
            assert!(!lower.contains("oauth"), "{path}");
            assert!(!lower.ends_with(".env"), "{path}");
            assert!(!lower.ends_with("auth.json"), "{path}");
            assert!(!lower.ends_with("apiler.md"), "{path}");
            assert!(!lower.ends_with(".codex/config.toml"), "{path}");
        }

        let delta_json = serde_json::to_string(&compare(&repo, &base, &head).unwrap()).unwrap();
        assert!(!delta_json.contains("my_token_file"));
        assert!(!delta_json.contains("auth.json"));
        assert!(!delta_json.contains("oauth/data.rs"));
    }

    #[test]
    fn yenilik_fails_closed_on_corrupt_board_but_delta_reports_it() {
        let repo = unique("board");
        fs::create_dir_all(repo.join("src")).unwrap();
        fs::create_dir_all(repo.join(".harness")).unwrap();
        let _guard = Repo(repo.clone());
        run(&repo, &["init", "--quiet"]);
        fs::write(repo.join("src/a.rs"), "pub fn alpha() {}\n").unwrap();
        fs::write(
            repo.join(".harness/hedefler.json"),
            r#"{"schema":"archify-hedef/1","features":[]}"#,
        )
        .unwrap();
        commit(&repo);
        let base = git(&repo, &["rev-parse", "HEAD"]).unwrap();
        fs::write(repo.join("src/b.rs"), "pub fn beta() {}\n").unwrap();
        fs::write(repo.join(".harness/hedefler.json"), "{broken").unwrap();
        commit(&repo);
        let head = git(&repo, &["rev-parse", "HEAD"]).unwrap();

        assert!(yenilik(&repo, &base, &head).is_err());
        let delta = compare(&repo, &base, &head).unwrap();
        assert!(
            delta.hedefler.durum.contains("bozuk") || delta.hedefler.durum.contains("okunamadi")
        );
    }

    #[test]
    fn yenilik_fails_closed_when_absent_meets_corrupt_either_direction() {
        // Direction 1: base has no board (absent), head board is corrupt.
        let repo = unique("ac1");
        fs::create_dir_all(repo.join("src")).unwrap();
        let _g1 = Repo(repo.clone());
        run(&repo, &["init", "--quiet"]);
        fs::write(
            repo.join("src/a.rs"),
            "pub fn alpha() {}
",
        )
        .unwrap();
        commit(&repo);
        let base = git(&repo, &["rev-parse", "HEAD"]).unwrap();
        fs::create_dir_all(repo.join(".harness")).unwrap();
        fs::write(repo.join(".harness/hedefler.json"), "{broken").unwrap();
        fs::write(
            repo.join("src/b.rs"),
            "pub fn beta() {}
",
        )
        .unwrap();
        commit(&repo);
        let head = git(&repo, &["rev-parse", "HEAD"]).unwrap();
        assert!(yenilik(&repo, &base, &head).is_err());

        // Direction 2: base board is corrupt, head board removed (absent).
        let repo2 = unique("ac2");
        fs::create_dir_all(repo2.join("src")).unwrap();
        fs::create_dir_all(repo2.join(".harness")).unwrap();
        let _g2 = Repo(repo2.clone());
        run(&repo2, &["init", "--quiet"]);
        fs::write(
            repo2.join("src/a.rs"),
            "pub fn alpha() {}
",
        )
        .unwrap();
        fs::write(repo2.join(".harness/hedefler.json"), "{broken").unwrap();
        commit(&repo2);
        let base2 = git(&repo2, &["rev-parse", "HEAD"]).unwrap();
        fs::remove_file(repo2.join(".harness/hedefler.json")).unwrap();
        fs::write(
            repo2.join("src/b.rs"),
            "pub fn beta() {}
",
        )
        .unwrap();
        commit(&repo2);
        let head2 = git(&repo2, &["rev-parse", "HEAD"]).unwrap();
        assert!(yenilik(&repo2, &base2, &head2).is_err());
    }

    #[test]
    fn gitlink_board_is_not_absence() {
        let repo = unique("gitlink");
        fs::create_dir_all(repo.join("src")).unwrap();
        let _g = Repo(repo.clone());
        run(&repo, &["init", "--quiet"]);
        fs::write(
            repo.join("src/a.rs"),
            "pub fn alpha() {}
",
        )
        .unwrap();
        commit(&repo);
        let base = git(&repo, &["rev-parse", "HEAD"]).unwrap();

        // Stage a source change, then place a gitlink (mode 160000) exactly at
        // the board path. ls-tree reports it as `160000 commit`, not a file.
        fs::write(
            repo.join("src/b.rs"),
            "pub fn beta() {}
",
        )
        .unwrap();
        run(&repo, &["add", "src/b.rs"]);
        let cache = format!("160000,{},.harness/hedefler.json", base);
        run(&repo, &["update-index", "--add", "--cacheinfo", &cache]);
        run(
            &repo,
            &[
                "-c",
                "user.name=Delta Test",
                "-c",
                "user.email=delta@example.invalid",
                "-c",
                "commit.gpgsign=false",
                "commit",
                "--quiet",
                "--allow-empty",
                "-m",
                "gitlink board",
            ],
        );
        let head = git(&repo, &["rev-parse", "HEAD"]).unwrap();

        // A present-but-unusable board is not absence: the producer reports it
        // as unreadable rather than "yok".
        let delta = compare(&repo, &base, &head).unwrap();
        assert!(delta.hedefler.durum.contains("okunamadi"));
        assert!(!delta.hedefler.durum.contains("head:yok"));
        // The evidence packet fails closed on the same repo.
        assert!(yenilik(&repo, &base, &head).is_err());
    }

    #[test]
    fn board_primary_wrong_blocks_legacy_valid_primary_ignores_legacy() {
        // (A) primary hedefler.json is a gitlink; legacy feature-list.json exists
        // as a regular file. A wrong primary must fail closed, not fall back.
        let repo = unique("boardA");
        fs::create_dir_all(repo.join("src")).unwrap();
        fs::create_dir_all(repo.join(".harness")).unwrap();
        let _ga = Repo(repo.clone());
        run(&repo, &["init", "--quiet"]);
        fs::write(
            repo.join("src/a.rs"),
            "pub fn alpha() {}
",
        )
        .unwrap();
        fs::write(repo.join(".harness/feature-list.json"), "[]").unwrap();
        commit(&repo);
        let base = git(&repo, &["rev-parse", "HEAD"]).unwrap();
        fs::write(
            repo.join("src/b.rs"),
            "pub fn beta() {}
",
        )
        .unwrap();
        run(&repo, &["add", "src/b.rs"]);
        let cache = format!("160000,{},.harness/hedefler.json", base);
        run(&repo, &["update-index", "--add", "--cacheinfo", &cache]);
        run(
            &repo,
            &[
                "-c",
                "user.name=T",
                "-c",
                "user.email=t@e.invalid",
                "-c",
                "commit.gpgsign=false",
                "commit",
                "--quiet",
                "--allow-empty",
                "-m",
                "a",
            ],
        );
        let head = git(&repo, &["rev-parse", "HEAD"]).unwrap();
        let d = compare(&repo, &base, &head).unwrap();
        assert!(
            d.hedefler.durum.contains("head:okunamadi"),
            "{}",
            d.hedefler.durum
        );
        assert!(yenilik(&repo, &base, &head).is_err());

        // (B) primary valid, legacy feature-list.json is a gitlink: the valid
        // primary wins and the unusable legacy must not block.
        let repo2 = unique("boardB");
        fs::create_dir_all(repo2.join("src")).unwrap();
        fs::create_dir_all(repo2.join(".harness")).unwrap();
        let _gb = Repo(repo2.clone());
        run(&repo2, &["init", "--quiet"]);
        fs::write(
            repo2.join("src/a.rs"),
            "pub fn alpha() {}
",
        )
        .unwrap();
        fs::write(
            repo2.join(".harness/hedefler.json"),
            r#"{"schema":"archify-hedef/1","features":[]}"#,
        )
        .unwrap();
        commit(&repo2);
        let base2 = git(&repo2, &["rev-parse", "HEAD"]).unwrap();
        fs::write(
            repo2.join("src/b.rs"),
            "pub fn beta() {}
",
        )
        .unwrap();
        run(&repo2, &["add", "src/b.rs"]);
        let cache2 = format!("160000,{},.harness/feature-list.json", base2);
        run(&repo2, &["update-index", "--add", "--cacheinfo", &cache2]);
        run(
            &repo2,
            &[
                "-c",
                "user.name=T",
                "-c",
                "user.email=t@e.invalid",
                "-c",
                "commit.gpgsign=false",
                "commit",
                "--quiet",
                "--allow-empty",
                "-m",
                "b",
            ],
        );
        let head2 = git(&repo2, &["rev-parse", "HEAD"]).unwrap();
        let d2 = compare(&repo2, &base2, &head2).unwrap();
        assert!(
            !d2.hedefler.durum.contains("okunamadi"),
            "{}",
            d2.hedefler.durum
        );
        assert!(yenilik(&repo2, &base2, &head2).is_ok());
    }

    #[test]
    fn snapshot_keeps_snapshot_prefix_and_repo_relative_sources() {
        let repo = unique("norm");
        fs::create_dir_all(repo.join("src")).unwrap();
        let _g = Repo(repo.clone());
        run(&repo, &["init", "--quiet"]);
        fs::write(
            repo.join("src/a.rs"),
            "pub fn alpha() {}
",
        )
        .unwrap();
        commit(&repo);
        let oid = git(&repo, &["rev-parse", "HEAD"]).unwrap();
        let snap = snapshot(&repo, &oid, "t").unwrap();
        assert!(
            snap.sources.iter().any(|p| p == "src/a.rs"),
            "{:?}",
            snap.sources
        );
        assert!(snap.sources.iter().all(|p| !p.starts_with("snapshot/")));
        assert!(!snap.graph.nodes.is_empty());
        assert!(snap
            .graph
            .nodes
            .iter()
            .all(|n| n.path.starts_with("snapshot/")));
    }

    #[test]
    fn verify_repo_root_accepts_paths_with_spaces() {
        let repo = unique("with space");
        fs::create_dir(&repo).unwrap();
        let _g = Repo(repo.clone());
        run(&repo, &["init", "--quiet"]);
        // The toplevel (with a space) must match the selected path exactly.
        assert!(verify_repo_root(&repo).is_ok());
        let top = git(&repo, &["rev-parse", "--show-toplevel"]).unwrap();
        assert_eq!(
            fs::canonicalize(&top).unwrap(),
            fs::canonicalize(&repo).unwrap()
        );
    }

    #[test]
    fn board_directory_is_unreadable_and_tree_listing_is_bounded() {
        let repo = unique("board-dir");
        let pano = repo.join(".harness/hedefler.json");
        fs::create_dir_all(&pano).unwrap();
        let _guard = Repo(repo.clone());
        run(&repo, &["init", "--quiet"]);
        fs::write(pano.join(".keep"), "").unwrap();
        commit(&repo);
        let head = resolve_revision(&repo, "HEAD").unwrap();
        assert_eq!(
            snapshot(&repo, &head, "t").unwrap().goal_status,
            "okunamadi"
        );
        let error = ls_tree_bounded(&repo, &head, 8).unwrap_err();
        assert!(error.to_string().contains("byte budget"));
    }

    #[cfg(unix)]
    #[test]
    fn private_dir_created_with_0700() {
        use std::os::unix::fs::PermissionsExt;
        let dir = unique("perm");
        create_private_dir(&dir).unwrap();
        let mode = fs::metadata(&dir).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o700);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn compares_commits_only_and_serializes_repeatably() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let repo = std::env::temp_dir().join(format!("delta-test-{}-{nonce}", std::process::id()));
        fs::create_dir(&repo).unwrap();
        let _guard = Repo(repo.clone());
        run(&repo, &["init", "--quiet"]);
        fs::create_dir_all(repo.join("src")).unwrap();
        fs::write(repo.join("src/a.rs"), "pub fn alpha() {}\n").unwrap();
        fs::create_dir_all(repo.join(".harness")).unwrap();
        fs::write(repo.join(".harness/hedefler.json"), r#"{"schema":"archify-hedef/1","features":[{"id":"H-1","name":"hedef","status":"todo"}]}"#).unwrap();
        commit(&repo);
        let base = git(&repo, &["rev-parse", "HEAD"]).unwrap();
        fs::remove_file(repo.join("src/a.rs")).unwrap();
        fs::write(repo.join("src/b.rs"), "pub fn beta() {}\n").unwrap();
        fs::write(repo.join(".harness/hedefler.json"), r#"{"schema":"archify-hedef/1","features":[{"id":"H-1","name":"hedef","status":"done"}]}"#).unwrap();
        commit(&repo);
        let head = git(&repo, &["rev-parse", "HEAD"]).unwrap();
        fs::write(repo.join("src/b.rs"), "DIRTY MUST NOT APPEAR\n").unwrap();
        let first = serde_json::to_string(&compare(&repo, &base, &head).unwrap()).unwrap();
        let second = serde_json::to_string(&compare(&repo, &base, &head).unwrap()).unwrap();
        assert_eq!(first, second);
        assert!(first.contains("archify-delta/1"));
        assert!(first.contains("src/a.rs") && first.contains("src/b.rs"));
        assert!(!first.contains("DIRTY MUST NOT APPEAR"));
        assert!(first.contains("\"once\":\"todo\",\"sonra\":\"done\""));
    }
    #[test]
    fn rejects_a_revision_that_is_not_a_commit() {
        let err = resolve_revision(Path::new("."), "not-a-real-delta-ref").unwrap_err();
        assert!(err.to_string().contains("git command failed"));
    }
    #[test]
    fn rejects_nested_repository_selection() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root =
            std::env::temp_dir().join(format!("delta-nested-{}-{nonce}", std::process::id()));
        fs::create_dir_all(root.join("nested")).unwrap();
        let _guard = Repo(root.clone());
        run(&root, &["init", "--quiet"]);
        assert!(verify_repo_root(&root.join("nested")).is_err());
    }
    #[test]
    fn invalid_board_is_not_treated_as_empty() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("delta-goals-{}-{nonce}", std::process::id()));
        fs::create_dir_all(root.join(".harness")).unwrap();
        let _guard = Repo(root.clone());
        fs::write(root.join(".harness/hedefler.json"), "{broken").unwrap();
        let (goals, status) = read_goals(&root);
        assert!(goals.is_none());
        assert!(status.contains("bozuk") || status.contains("okunamadi"));
    }
    #[test]
    fn valid_empty_board_is_distinct_from_invalid() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("delta-empty-{}-{nonce}", std::process::id()));
        fs::create_dir_all(root.join(".harness")).unwrap();
        let _guard = Repo(root.clone());
        fs::write(
            root.join(".harness/hedefler.json"),
            r#"{"schema":"archify-hedef/1","features":[]}"#,
        )
        .unwrap();
        let (goals, status) = read_goals(&root);
        assert_eq!(goals, Some(BTreeMap::new()));
        assert!(status.starts_with("gecerli-bos-"));
    }
    #[test]
    fn invalid_goal_board_keeps_architecture_delta_but_emits_no_goal_changes() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let repo = std::env::temp_dir().join(format!(
            "delta-invalid-goals-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir_all(repo.join("src")).unwrap();
        fs::create_dir_all(repo.join(".harness")).unwrap();
        let _guard = Repo(repo.clone());
        run(&repo, &["init", "--quiet"]);
        fs::write(
            repo.join("src/a.rs"),
            "pub fn alpha() {}
",
        )
        .unwrap();
        fs::write(
            repo.join(".harness/hedefler.json"),
            r#"{"schema":"archify-hedef/1","features":[]}"#,
        )
        .unwrap();
        commit(&repo);
        let base = git(&repo, &["rev-parse", "HEAD"]).unwrap();
        fs::write(
            repo.join("src/b.rs"),
            "pub fn beta() {}
",
        )
        .unwrap();
        fs::write(repo.join(".harness/hedefler.json"), "{broken").unwrap();
        commit(&repo);
        let head = git(&repo, &["rev-parse", "HEAD"]).unwrap();
        let delta = compare(&repo, &base, &head).unwrap();
        assert!(!delta.mimari.eklenen.eq(&0));
        assert!(delta.hedefler.degisiklikler.is_empty());
        assert!(
            delta.hedefler.durum.contains("head:bozuk")
                || delta.hedefler.durum.contains("head:okunamadi")
        );
    }
    #[test]
    fn rejects_windows_unsafe_and_device_paths() {
        for path in [
            "CON.rs",
            "aux.txt",
            "name. ",
            "file:stream.rs",
            "COM1.data",
            "LPT³.log",
        ] {
            assert!(!safe_path(Path::new(path)), "accepted {path}");
        }
        assert!(safe_path(Path::new("src/main.rs")));
    }
}
