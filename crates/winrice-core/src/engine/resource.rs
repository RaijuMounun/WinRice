//! Resources: what the engine manages, and the states they can be in
//! (spec 003 §3).
//!
//! A resource key is stable text such as `file:{RoamingAppData}\yasb\config.yaml`
//! or `regval:HKCU\Software\X|Name`. Paths start with a known-folder token and
//! are resolved at run time, so a moved profile folder still works.
//! Keys compare case-insensitively, like Windows.

use super::hash::Hash;
use crate::sys::{Fs, HkcuKey, Node, RegKind, RegValue, SysError, SysResult};
use std::cmp::Ordering;
use std::fmt;
use std::path::{Path, PathBuf};

/// A known folder that every managed path starts from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Token {
    Profile,
    RoamingAppData,
    LocalAppData,
    /// WinRice's own state folder (`%LOCALAPPDATA%\<bundle id>`).
    State,
}

impl Token {
    const ALL: [Self; 4] = [
        Self::Profile,
        Self::RoamingAppData,
        Self::LocalAppData,
        Self::State,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::Profile => "Profile",
            Self::RoamingAppData => "RoamingAppData",
            Self::LocalAppData => "LocalAppData",
            Self::State => "State",
        }
    }
}

/// Where each token points on this machine. In tests and in the M1 CLI every
/// token points into a temp folder (spec 003 §9).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Roots {
    pub profile: PathBuf,
    pub roaming_app_data: PathBuf,
    pub local_app_data: PathBuf,
    pub state: PathBuf,
}

impl Roots {
    pub fn get(&self, token: Token) -> &PathBuf {
        match token {
            Token::Profile => &self.profile,
            Token::RoamingAppData => &self.roaming_app_data,
            Token::LocalAppData => &self.local_app_data,
            Token::State => &self.state,
        }
    }

    /// The real path of a managed path, as text only. Every part was checked
    /// when the `VPath` was made, so the text stays under the token's folder,
    /// but a junction in a folder on the way could still lead elsewhere:
    /// anything that acts on the path uses [`Self::resolve`].
    pub fn join(&self, path: &VPath) -> PathBuf {
        let mut p = self.get(path.token).clone();
        for part in &path.parts {
            p.push(part);
        }
        p
    }

    /// The real path of a managed path, after checking that no folder between
    /// the token's folder and the last part is a link (ADR 0003 §6). The last
    /// part itself is checked by every [`Fs`] call. Without this, a junction
    /// such as `%APPDATA%\yasb` pointing into a dotfiles repository would
    /// send writes there.
    ///
    /// The token's folder itself is trusted: Windows folder redirection moves
    /// known folders on purpose. A link made between this check and the write
    /// is not caught; making one needs the same rights as editing the files.
    pub fn resolve(&self, fs: &dyn Fs, path: &VPath) -> SysResult<PathBuf> {
        if path.parts.iter().any(|p| crate::winname::is_short_name(p)) {
            return Err(SysError::InvalidPath(
                "an 8.3 short name; use the long name".into(),
            ));
        }
        if self.is_own_state(&self.join(path)) {
            return Err(SysError::InvalidPath(
                "WinRice's own state: under the state folder only packs may be managed".into(),
            ));
        }
        let mut p = self.get(path.token).clone();
        let folders = path.parts.len().saturating_sub(1);
        let mut checking = true;
        for (i, part) in path.parts.iter().enumerate() {
            p.push(part);
            if !checking || i == folders {
                continue;
            }
            match fs.node(&p)? {
                Node::Dir => {}
                // Nothing exists below a missing folder: no link either.
                Node::Absent => checking = false,
                Node::Link => return Err(SysError::LinkRefused),
                // A file where a folder should be: nothing below it exists.
                Node::File { .. } => checking = false,
            }
        }
        Ok(p)
    }
}

impl Roots {
    /// Whether `path` is WinRice's own state (database, store, lock, plans,
    /// logs): anything in the state folder except its `packs` folder (spec
    /// 003 §9). Checked by path, whatever the token, so a root that overlaps
    /// the state folder can't reach it either. Compared case-insensitively.
    pub fn is_own_state(&self, path: &Path) -> bool {
        let fold = |p: &Path| {
            crate::sys::fold_case(&p.to_string_lossy().replace('/', "\\"))
                .trim_end_matches('\\')
                .to_owned()
        };
        let state = fold(&self.state);
        let path = fold(path);
        let inside = |root: &str| path == root || path.starts_with(&format!("{root}\\"));
        inside(&state) && !inside(&format!("{state}\\PACKS"))
    }
}

/// Why a resource key was refused.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("invalid resource key {key:?}: {why}")]
pub struct KeyError {
    pub key: String,
    pub why: &'static str,
}

fn key_error(key: &str, why: &'static str) -> KeyError {
    KeyError {
        key: key.to_owned(),
        why,
    }
}

/// A path under a known folder: `{Token}\part\part`.
#[derive(Debug, Clone)]
pub struct VPath {
    pub token: Token,
    parts: Vec<String>,
}

/// Windows' own name rules ([`crate::winname`], shared with the validator),
/// plus `{}` that the key syntax uses.
fn check_name(part: &str) -> Result<(), &'static str> {
    use crate::winname::{NameError, check_segment};
    match check_segment(part) {
        Ok(()) if part.contains(['{', '}']) => Err("character not allowed in a file name"),
        Ok(()) => Ok(()),
        Err(NameError::Dots) => Err("empty, '.' or '..' path part"),
        Err(NameError::Stream | NameError::Character) => {
            Err("character not allowed in a file name")
        }
        Err(NameError::Trailing) => Err("file names can't end with a dot or a space on Windows"),
        Err(NameError::Device) => Err("reserved device name"),
    }
}

impl VPath {
    /// Parses `{Token}\a\b`. The token alone (no parts) is not a managed path.
    pub fn parse(s: &str) -> Result<Self, KeyError> {
        let rest = s
            .strip_prefix('{')
            .ok_or_else(|| key_error(s, "path must start with a {Token}"))?;
        let (name, rest) = rest
            .split_once('}')
            .ok_or_else(|| key_error(s, "unclosed {Token}"))?;
        let token = Token::ALL
            .into_iter()
            .find(|t| t.name() == name)
            .ok_or_else(|| key_error(s, "unknown token"))?;
        let rest = rest
            .strip_prefix('\\')
            .ok_or_else(|| key_error(s, "a path is needed after the token"))?;
        let parts: Vec<String> = rest.split('\\').map(str::to_owned).collect();
        for part in &parts {
            check_name(part).map_err(|why| key_error(s, why))?;
        }
        Ok(Self { token, parts })
    }

    /// The parent path, or `None` when this is directly under the token.
    pub fn parent(&self) -> Option<Self> {
        (self.parts.len() > 1).then(|| Self {
            token: self.token,
            parts: self.parts[..self.parts.len() - 1].to_vec(),
        })
    }

    /// Number of parts below the token.
    pub fn depth(&self) -> usize {
        self.parts.len()
    }
}

impl fmt::Display for VPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{{{}}}", self.token.name())?;
        for part in &self.parts {
            write!(f, "\\{part}")?;
        }
        Ok(())
    }
}

/// What kind of thing a key names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum KeyKind {
    Dir,
    File,
    RegKey,
    RegValue,
}

#[derive(Debug, Clone)]
enum Target {
    Dir(VPath),
    File(VPath),
    RegKey(HkcuKey),
    RegValue(HkcuKey, String),
}

/// A managed resource. Equality and order ignore case, like Windows.
#[derive(Debug, Clone)]
pub struct ResourceKey {
    target: Target,
    text: String,
    folded: String,
}

impl ResourceKey {
    pub fn parse(s: &str) -> Result<Self, KeyError> {
        let (prefix, rest) = s
            .split_once(':')
            .ok_or_else(|| key_error(s, "missing kind prefix"))?;
        let target = match prefix {
            "dir" => Target::Dir(VPath::parse(rest)?),
            "file" => Target::File(VPath::parse(rest)?),
            "regkey" => Target::RegKey(parse_hkcu(s, rest)?),
            "regval" => {
                let (key, name) = rest
                    .split_once('|')
                    .ok_or_else(|| key_error(s, "regval needs key|name"))?;
                if name.contains(['|', '\0']) {
                    return Err(key_error(s, "bad value name"));
                }
                Target::RegValue(parse_hkcu(s, key)?, name.to_owned())
            }
            _ => return Err(key_error(s, "unknown kind")),
        };
        Ok(Self::from_target(target))
    }

    fn from_target(target: Target) -> Self {
        let text = match &target {
            Target::Dir(p) => format!("dir:{p}"),
            Target::File(p) => format!("file:{p}"),
            Target::RegKey(k) => format!("regkey:{k}"),
            Target::RegValue(k, n) => format!("regval:{k}|{n}"),
        };
        let folded = crate::sys::fold_case(&text);
        Self {
            target,
            text,
            folded,
        }
    }

    pub fn dir(path: VPath) -> Self {
        Self::from_target(Target::Dir(path))
    }

    pub fn file(path: VPath) -> Self {
        Self::from_target(Target::File(path))
    }

    pub fn reg_key(key: HkcuKey) -> Self {
        Self::from_target(Target::RegKey(key))
    }

    pub fn reg_value(key: HkcuKey, name: &str) -> Self {
        Self::from_target(Target::RegValue(key, name.to_owned()))
    }

    pub fn kind(&self) -> KeyKind {
        match self.target {
            Target::Dir(_) => KeyKind::Dir,
            Target::File(_) => KeyKind::File,
            Target::RegKey(_) => KeyKind::RegKey,
            Target::RegValue(..) => KeyKind::RegValue,
        }
    }

    pub fn as_str(&self) -> &str {
        &self.text
    }

    /// The path of a `dir:` or `file:` key.
    pub fn path(&self) -> Option<&VPath> {
        match &self.target {
            Target::Dir(p) | Target::File(p) => Some(p),
            _ => None,
        }
    }

    /// The registry key of a `regkey:` key, or the key holding a `regval:`.
    pub fn hkcu_key(&self) -> Option<&HkcuKey> {
        match &self.target {
            Target::RegKey(k) | Target::RegValue(k, _) => Some(k),
            _ => None,
        }
    }

    pub fn value_name(&self) -> Option<&str> {
        match &self.target {
            Target::RegValue(_, n) => Some(n),
            _ => None,
        }
    }

    /// How deep the key is: path parts, or registry key levels. Used to
    /// create parents first and remove children first.
    pub fn depth(&self) -> usize {
        match &self.target {
            Target::Dir(p) | Target::File(p) => p.depth(),
            Target::RegKey(k) | Target::RegValue(k, _) => k.as_str().split('\\').count(),
        }
    }

    /// Whether `state` makes sense for this kind of key.
    pub fn accepts(&self, state: &ResourceState) -> bool {
        matches!(
            (self.kind(), state),
            (_, ResourceState::Absent)
                | (KeyKind::Dir, ResourceState::Dir)
                | (KeyKind::File, ResourceState::File { .. })
                | (KeyKind::RegKey, ResourceState::RegKey)
                | (KeyKind::RegValue, ResourceState::RegValue(_))
        )
    }
}

fn parse_hkcu(whole: &str, s: &str) -> Result<HkcuKey, KeyError> {
    let rest = s
        .strip_prefix("HKCU\\")
        .ok_or_else(|| key_error(whole, "registry keys must be under HKCU\\"))?;
    if rest.contains(['|', '\0']) {
        return Err(key_error(whole, "bad registry key"));
    }
    HkcuKey::new(rest).map_err(|_| key_error(whole, "bad registry key"))
}

impl PartialEq for ResourceKey {
    fn eq(&self, other: &Self) -> bool {
        self.folded == other.folded
    }
}

impl Eq for ResourceKey {}

impl PartialOrd for ResourceKey {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for ResourceKey {
    fn cmp(&self, other: &Self) -> Ordering {
        self.folded.cmp(&other.folded)
    }
}

impl std::hash::Hash for ResourceKey {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.folded.hash(state);
    }
}

impl fmt::Display for ResourceKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

/// The state of one resource (spec 003 §3.2). File content lives in the
/// store; registry data is raw and never expanded.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ResourceState {
    Absent,
    File { hash: Hash, size: u64 },
    Dir,
    RegKey,
    RegValue(RegValue),
}

impl ResourceState {
    /// The text stored in the database.
    pub fn to_db(&self) -> String {
        match self {
            Self::Absent => "absent".into(),
            Self::Dir => "dir".into(),
            Self::RegKey => "regkey".into(),
            Self::File { hash, size } => format!("file:{hash}:{size}"),
            Self::RegValue(v) => {
                let mut s = format!("regval:{}:", kind_name(v.kind));
                for b in &v.data {
                    s.push_str(&format!("{b:02x}"));
                }
                s
            }
        }
    }

    pub fn from_db(s: &str) -> Option<Self> {
        match s {
            "absent" => return Some(Self::Absent),
            "dir" => return Some(Self::Dir),
            "regkey" => return Some(Self::RegKey),
            _ => {}
        }
        if let Some(rest) = s.strip_prefix("file:") {
            let (hash, size) = rest.split_once(':')?;
            return Some(Self::File {
                hash: Hash::parse(hash)?,
                size: size.parse().ok()?,
            });
        }
        let rest = s.strip_prefix("regval:")?;
        let (kind, hex) = rest.split_once(':')?;
        if hex.len() % 2 != 0 {
            return None;
        }
        let data = (0..hex.len())
            .step_by(2)
            .map(|i| {
                let pair = hex.get(i..i + 2)?;
                if pair.bytes().any(|b| b.is_ascii_uppercase()) {
                    return None;
                }
                u8::from_str_radix(pair, 16).ok()
            })
            .collect::<Option<Vec<u8>>>()?;
        Some(Self::RegValue(RegValue {
            kind: kind_from_name(kind)?,
            data,
        }))
    }
}

fn kind_name(kind: RegKind) -> &'static str {
    match kind {
        RegKind::Sz => "sz",
        RegKind::ExpandSz => "expand_sz",
        RegKind::MultiSz => "multi_sz",
        RegKind::Dword => "dword",
        RegKind::Qword => "qword",
        RegKind::Binary => "binary",
    }
}

fn kind_from_name(s: &str) -> Option<RegKind> {
    Some(match s {
        "sz" => RegKind::Sz,
        "expand_sz" => RegKind::ExpandSz,
        "multi_sz" => RegKind::MultiSz,
        "dword" => RegKind::Dword,
        "qword" => RegKind::Qword,
        "binary" => RegKind::Binary,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Architecture review finding 5 (2026-12-18): the engine and the
    /// validator must agree on device names; `COM0` and `COM¹` open devices too.
    #[test]
    fn device_names_match_the_validator() {
        for name in ["COM0", "lpt0.txt", "COM¹", "LPT³.png", "CON", "nul.css"] {
            let key = format!(r"file:{{Profile}}\{name}");
            assert!(ResourceKey::parse(&key).is_err(), "{key} must be refused");
        }
    }

    #[test]
    fn keys_round_trip_and_ignore_case() {
        for s in [
            r"file:{RoamingAppData}\yasb\config.yaml",
            r"dir:{State}\packs\a@1",
            r"regkey:HKCU\Software\WinRice-Test",
            r"regval:HKCU\Software\Microsoft\Windows\CurrentVersion\Run|YASB",
            r"regval:HKCU\Software\X|",
        ] {
            let k = ResourceKey::parse(s).expect(s);
            assert_eq!(k.as_str(), s);
            assert_eq!(ResourceKey::parse(&k.to_string()).expect("again"), k);
        }
        let a = ResourceKey::parse(r"file:{Profile}\A\Config.YAML").expect("a");
        let b = ResourceKey::parse(r"file:{Profile}\a\config.yaml").expect("b");
        assert_eq!(a, b);
    }

    #[test]
    fn bad_keys_are_refused() {
        for s in [
            r"file:{Profile}",
            r"file:{Profile}\",
            r"file:{Profile}\..\x",
            r"file:{Profile}\a\.\b",
            r"file:{Profile}\a\\b",
            r"file:{Nope}\a",
            r"file:C:\Windows\x",
            r"file:{Profile}\a:stream",
            r"file:{Profile}\CON",
            r"file:{Profile}\nul.txt",
            r"file:{Profile}\trailing.",
            r"file:{Profile}\a/b",
            "file:{Profile}\\a\u{1}b",
            r"regkey:HKLM\Software\X",
            r"regkey:HKCU\",
            r"regval:HKCU\Software\X",
            r"regval:HKCU\Software\X|a|b",
            r"other:x",
            "nocolon",
        ] {
            assert!(ResourceKey::parse(s).is_err(), "{s} must be refused");
        }
    }

    #[test]
    fn resolve_stays_under_the_root() {
        let roots = Roots {
            profile: PathBuf::from(r"C:\P"),
            roaming_app_data: PathBuf::from(r"C:\R"),
            local_app_data: PathBuf::from(r"C:\L"),
            state: PathBuf::from(r"C:\S"),
        };
        let k = ResourceKey::parse(r"file:{RoamingAppData}\yasb\config.yaml").expect("k");
        // Compared as Windows writes paths: off Windows, `PathBuf::push`
        // joins with `/`, which the fake accepts as a separator too.
        let win = |p: &PathBuf| p.to_string_lossy().replace('/', "\\");
        let want = PathBuf::from(r"C:\R\yasb\config.yaml");
        assert_eq!(win(&roots.join(k.path().expect("path"))), win(&want));

        let sys = crate::sys::fake::FakeSystem::new();
        let path = k.path().expect("path");
        let resolved =
            |sys: &crate::sys::fake::FakeSystem| roots.resolve(sys, path).map(|p| win(&p));
        sys.add_dir_all(r"C:\R");
        assert_eq!(resolved(&sys), Ok(win(&want)), "folder absent");
        sys.add_dir_all(r"C:\R\yasb");
        assert_eq!(resolved(&sys), Ok(win(&want)), "folder present");
        // The last part is left to the Fs call that acts on it.
        sys.put_link(&want);
        assert_eq!(resolved(&sys), Ok(win(&want)));
    }

    /// Review finding 5: a junction in a folder on the way is refused, not
    /// followed into another tree.
    #[test]
    fn resolve_refuses_a_link_on_the_way() {
        let roots = Roots {
            profile: PathBuf::from(r"C:\P"),
            roaming_app_data: PathBuf::from(r"C:\R"),
            local_app_data: PathBuf::from(r"C:\L"),
            state: PathBuf::from(r"C:\S"),
        };
        let sys = crate::sys::fake::FakeSystem::new();
        sys.add_dir_all(r"C:\R\a");
        sys.put_link(r"C:\R\a\yasb");
        let k = ResourceKey::parse(r"file:{RoamingAppData}\a\yasb\themes\config.yaml").expect("k");
        assert_eq!(
            roots.resolve(&sys, k.path().expect("path")),
            Err(SysError::LinkRefused)
        );
    }

    /// Review finding 3 (2026-12-08): no key reaches WinRice's database,
    /// store, lock, plans or logs, whichever token it uses; packs are fine.
    #[test]
    fn resolve_refuses_winrice_own_state() {
        let roots = Roots {
            profile: PathBuf::from(r"C:\P"),
            roaming_app_data: PathBuf::from(r"C:\R"),
            local_app_data: PathBuf::from(r"C:\L"),
            state: PathBuf::from(r"C:\L\WinRice"),
        };
        let sys = crate::sys::fake::FakeSystem::new();
        sys.add_dir_all(r"C:\L\WinRice\packs\a");
        sys.add_dir_all(r"C:\L\WinRice\store\55");
        for refused in [
            r"file:{State}\winrice.db",
            r"file:{State}\winrice.db-wal",
            r"file:{State}\store\55\5500",
            r"dir:{State}\store",
            r"file:{State}\lock",
            r"dir:{State}\plans",
            r"file:{LocalAppData}\winrice\STORE\55\5500",
            r"dir:{LocalAppData}\WinRice",
            // 8.3 short names may lead to the same folder (review finding 4,
            // 2026-12-18); refused anywhere.
            r"file:{LocalAppData}\WINRIC~1\winrice.db",
            r"file:{Profile}\DOCUM~12\x.txt",
        ] {
            let k = ResourceKey::parse(refused).expect(refused);
            assert!(
                matches!(
                    roots.resolve(&sys, k.path().expect("path")),
                    Err(SysError::InvalidPath(_))
                ),
                "{refused} must be refused"
            );
        }
        for allowed in [
            r"dir:{State}\packs",
            r"file:{State}\packs\a\theme.css",
            r"file:{LocalAppData}\WinRice\Packs\a\x",
            r"file:{LocalAppData}\WinRice2\x",
            r"file:{Profile}\a~b\x.txt",
            r"file:{Profile}\name~1.longext\x",
        ] {
            let k = ResourceKey::parse(allowed).expect(allowed);
            assert!(
                roots.resolve(&sys, k.path().expect("path")).is_ok(),
                "{allowed} is allowed"
            );
        }
    }

    #[test]
    fn states_round_trip() {
        let states = [
            ResourceState::Absent,
            ResourceState::Dir,
            ResourceState::RegKey,
            ResourceState::File {
                hash: Hash::of(b"x"),
                size: 1,
            },
            ResourceState::RegValue(RegValue {
                kind: RegKind::ExpandSz,
                data: vec![0, 1, 0xff],
            }),
            ResourceState::RegValue(RegValue {
                kind: RegKind::Binary,
                data: vec![],
            }),
        ];
        for s in states {
            assert_eq!(ResourceState::from_db(&s.to_db()), Some(s.clone()), "{s:?}");
        }
        for bad in [
            "",
            "file:zz:1",
            "regval:sz:0",
            "regval:sz:AB",
            "regval:nope:00",
        ] {
            assert_eq!(ResourceState::from_db(bad), None, "{bad}");
        }
    }

    #[test]
    fn keys_accept_matching_states() {
        let f = ResourceKey::parse(r"file:{Profile}\a").expect("f");
        assert!(f.accepts(&ResourceState::Absent));
        assert!(!f.accepts(&ResourceState::Dir));
        let d = ResourceKey::parse(r"dir:{Profile}\a").expect("d");
        assert!(d.accepts(&ResourceState::Dir));
    }

    #[test]
    fn parents_ordering_and_hashing() {
        let k = |s: &str| ResourceKey::parse(s).expect(s);
        let p = |s: &str| VPath::parse(s).expect(s);
        assert!(p(r"{Profile}\a").parent().is_none());
        assert_eq!(
            p(r"{Profile}\a\b").parent().map(|x| x.to_string()),
            Some(r"{Profile}\a".into())
        );
        let a = k(r"file:{Profile}\a");
        let b = k(r"file:{Profile}\B");
        assert!(a < b && b > a, "ordered by the folded text");
        assert_eq!(a.partial_cmp(&b), Some(std::cmp::Ordering::Less));
        let hash = |x: &ResourceKey| {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            x.hash(&mut h);
            h.finish()
        };
        assert_eq!(hash(&a), hash(&k(r"file:{Profile}\A")), "case-folded");
        assert_ne!(hash(&a), hash(&b));
    }

    #[test]
    fn braces_are_refused_in_a_path_part() {
        for s in [
            r"file:{Profile}\a{b",
            r"file:{Profile}\a}b",
            r"dir:{Profile}\x\{y}",
        ] {
            assert!(ResourceKey::parse(s).is_err(), "{s}");
        }
        assert_eq!(
            check_name("a{b"),
            Err("character not allowed in a file name")
        );
    }

    #[test]
    fn every_registry_kind_round_trips_through_the_database_text() {
        use crate::sys::{RegKind, RegValue};
        for kind in [
            RegKind::Sz,
            RegKind::ExpandSz,
            RegKind::MultiSz,
            RegKind::Dword,
            RegKind::Qword,
            RegKind::Binary,
        ] {
            let s = ResourceState::RegValue(RegValue {
                kind,
                data: vec![1, 0, 0, 0, 0, 0, 0, 0],
            });
            assert_eq!(
                ResourceState::from_db(&s.to_db()),
                Some(s.clone()),
                "{kind:?}"
            );
        }
    }
}
