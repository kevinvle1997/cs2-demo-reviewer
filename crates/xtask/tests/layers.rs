use std::collections::VecDeque;
use std::path::Path;
use std::sync::LazyLock;

use cargo_metadata::{DependencyKind, Metadata, MetadataCommand, NodeDep, Package, PackageId};

const ENGINE: &str = "csmango_engine";
const APP: &str = "csmango";
const WORKER: &str = "csmango_worker";
const FEATURE_PREFIX: &str = "csmango_feature_";
const DEMO_DRIVER: &str = "csmango_driver_demoparser";
const OS_DRIVER: &str = "csmango_driver_os";
const LIBRARY_DRIVER: &str = "csmango_driver_library";
const PARQUET_DRIVER: &str = "csmango_driver_parquet";
const SQLITE_DRIVER: &str = "csmango_driver_sqlite";
const DOWNLOAD_DRIVER: &str = "csmango_driver_download";
const DRIVER_PREFIX: &str = "csmango_driver_";
const TOOLING: &str = "xtask";

const ASYNC_RUNTIMES: &[&str] = &["tokio", "async-std", "smol"];
const DATABASE_PACKAGES: &[&str] = &["rusqlite", "csmango_driver_sqlite"];

enum Library {
    Package(&'static str),
    GpuiFamily,
}

struct OwnedLibrary {
    library: Library,
    owner: &'static str,
}

/// One row per library. `parser` and `csgoproto` are demoparser2's own package names.
const OWNED_LIBRARIES: &[OwnedLibrary] = &[
    OwnedLibrary {
        library: Library::Package("sysinfo"),
        owner: OS_DRIVER,
    },
    OwnedLibrary {
        library: Library::Package("dirs"),
        owner: OS_DRIVER,
    },
    OwnedLibrary {
        library: Library::Package("windows-sys"),
        owner: OS_DRIVER,
    },
    OwnedLibrary {
        library: Library::Package("libc"),
        owner: OS_DRIVER,
    },
    OwnedLibrary {
        library: Library::Package("jiff"),
        owner: OS_DRIVER,
    },
    OwnedLibrary {
        library: Library::Package("parser"),
        owner: DEMO_DRIVER,
    },
    OwnedLibrary {
        library: Library::Package("csgoproto"),
        owner: DEMO_DRIVER,
    },
    OwnedLibrary {
        library: Library::Package("ahash"),
        owner: DEMO_DRIVER,
    },
    OwnedLibrary {
        library: Library::Package("blake3"),
        owner: LIBRARY_DRIVER,
    },
    OwnedLibrary {
        library: Library::Package("zstd"),
        owner: LIBRARY_DRIVER,
    },
    OwnedLibrary {
        library: Library::Package("bzip2-rs"),
        owner: LIBRARY_DRIVER,
    },
    OwnedLibrary {
        library: Library::Package("flate2"),
        owner: LIBRARY_DRIVER,
    },
    OwnedLibrary {
        library: Library::Package("parquet"),
        owner: PARQUET_DRIVER,
    },
    OwnedLibrary {
        library: Library::Package("rusqlite"),
        owner: SQLITE_DRIVER,
    },
    OwnedLibrary {
        library: Library::Package("ureq"),
        owner: DOWNLOAD_DRIVER,
    },
    OwnedLibrary {
        library: Library::Package("zip"),
        owner: DOWNLOAD_DRIVER,
    },
    OwnedLibrary {
        library: Library::Package("miniz_oxide"),
        owner: DOWNLOAD_DRIVER,
    },
    OwnedLibrary {
        library: Library::Package("futures-channel"),
        owner: APP,
    },
    OwnedLibrary {
        library: Library::Package("image"),
        owner: APP,
    },
    OwnedLibrary {
        library: Library::Package("zune-jpeg"),
        owner: APP,
    },
    OwnedLibrary {
        library: Library::GpuiFamily,
        owner: APP,
    },
];

static WORKSPACE: LazyLock<Metadata> = LazyLock::new(|| {
    let root_manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Cargo.toml");
    MetadataCommand::new()
        .manifest_path(root_manifest)
        .exec()
        .expect("cargo metadata reads this workspace")
});

struct Named<'a> {
    krate: &'a str,
    dependency: &'a str,
}

struct Linked<'a> {
    package: &'a PackageId,
    brought_by: &'a PackageId,
}

#[test]
fn the_rules_name_crates_that_exist() {
    let ours = our_crates();
    for name in [
        ENGINE,
        APP,
        WORKER,
        OS_DRIVER,
        DEMO_DRIVER,
        LIBRARY_DRIVER,
        PARQUET_DRIVER,
        SQLITE_DRIVER,
        DOWNLOAD_DRIVER,
    ] {
        let exists = ours.iter().any(|krate| krate.name == name);
        assert!(
            exists,
            "crates/{name} exists. If it was renamed, rename it in this test too, or its rules \
             hold nothing."
        );
    }
}

#[test]
fn the_engine_depends_on_no_other_crate_of_ours() {
    let broken = broken_names(
        |named| named.krate == ENGINE && is_ours(named.dependency),
        "The engine depends on no other crate of ours: put the code in the engine, or pass it in \
         through a driver trait.",
    );
    assert_holds(&broken);
}

#[test]
fn a_driver_and_a_feature_depend_on_the_engine_alone() {
    let broken = broken_names(
        |named| {
            let is_below_the_shells = is_driver(named.krate) || is_feature(named.krate);
            is_below_the_shells && is_ours(named.dependency) && named.dependency != ENGINE
        },
        "A driver and a feature crate depend on the engine and on no other crate of ours, so \
         one feature never reaches into another: what two of them share belongs in the engine.",
    );
    assert_holds(&broken);
}

#[test]
fn only_the_shells_depend_on_a_driver() {
    let broken = broken_names(
        |named| is_driver(named.dependency) && !is_shell(named.krate),
        "Only the shells, csmango and csmango_worker, depend on a driver: they build it once and \
         pass it in as the engine's trait.",
    );
    assert_holds(&broken);
}

#[test]
fn nothing_depends_on_xtask() {
    let broken = broken_names(
        |named| named.dependency == TOOLING,
        "xtask is tooling and nothing depends on it: code two crates need lives in the engine.",
    );
    assert_holds(&broken);
}

#[test]
fn an_outside_library_is_named_by_its_owner_alone() {
    let broken: Vec<String> = OWNED_LIBRARIES.iter().flat_map(broken_owner).collect();
    assert_holds(&broken);
}

#[test]
fn every_outside_library_a_driver_names_has_its_row_in_the_table() {
    let broken = broken_names(
        |named| {
            let is_owned = OWNED_LIBRARIES
                .iter()
                .any(|row| covers(&row.library, named.dependency));
            is_driver(named.krate) && !is_ours(named.dependency) && !is_owned
        },
        "A library a driver depends on has a row in OWNED_LIBRARIES naming that driver, so no \
         other crate can start to depend on it unseen.",
    );
    assert_holds(&broken);
}

#[test]
fn the_app_never_links_the_demo_driver() {
    let broken = broken_links(
        |krate| krate == APP,
        |package| package == DEMO_DRIVER,
        "The app never links the demo parser: parsing runs in csmango_worker, a process of its \
         own, so a parser crash cannot reach the window.",
    );
    assert_holds(&broken);
}

#[test]
fn the_worker_links_no_gpui_and_no_database() {
    let broken = broken_links(
        |krate| krate == WORKER,
        |package| is_gpui(package) || DATABASE_PACKAGES.contains(&package),
        "The worker links no GPUI and no database: it is a command line, and the app's process \
         is the one that owns SQLite.",
    );
    assert_holds(&broken);
}

#[test]
fn only_the_app_links_gpui() {
    let broken = broken_links(
        |krate| krate != APP,
        is_gpui,
        "Only csmango, the app, links GPUI: move the view code into crates/csmango, or keep the \
         crate free of GPUI types.",
    );
    assert_holds(&broken);
}

#[test]
fn no_async_runtime_is_linked_below_the_app() {
    let broken = broken_links(
        |krate| krate != APP,
        |package| ASYNC_RUNTIMES.contains(&package),
        "The engine, the drivers, the feature crates and the worker link no async runtime: they are \
         plain blocking code. Find a blocking library, or turn off the feature that brings it.",
    );
    assert_holds(&broken);
}

fn assert_holds(broken: &[String]) {
    assert!(
        broken.is_empty(),
        "every crate keeps this layer rule, but:\n{}",
        broken.join("\n")
    );
}

fn broken_names(breaks: impl Fn(&Named<'_>) -> bool, rule: &str) -> Vec<String> {
    declared_dependencies()
        .iter()
        .filter(|named| breaks(named))
        .map(|named| format!("{} depends on {}. {rule}", named.krate, named.dependency))
        .collect()
}

fn broken_owner(row: &OwnedLibrary) -> Vec<String> {
    declared_dependencies()
        .iter()
        .filter(|named| covers(&row.library, named.dependency) && named.krate != row.owner)
        .map(|named| owner_sentence(named, row.owner))
        .collect()
}

fn owner_sentence(named: &Named<'_>, owner: &str) -> String {
    format!(
        "{} names {} in its Cargo.toml. {owner} is the one crate that depends on that library, \
         and its types stop there: remove the dependency from {}.",
        named.krate, named.dependency, named.krate
    )
}

fn broken_links(
    checked: impl Fn(&str) -> bool,
    banned: impl Fn(&str) -> bool,
    rule: &str,
) -> Vec<String> {
    our_crates()
        .into_iter()
        .filter(|krate| checked(&krate.name))
        .filter_map(|krate| chain_to_banned(krate, &banned))
        .map(|chain| format!("{chain}. {rule}"))
        .collect()
}

fn our_crates() -> Vec<&'static Package> {
    let crates_folder = WORKSPACE.workspace_root.join("crates");
    WORKSPACE
        .workspace_packages()
        .into_iter()
        .filter(|package| package.manifest_path.starts_with(&crates_folder))
        .filter(|package| package.name != TOOLING)
        .collect()
}

fn declared_dependencies() -> Vec<Named<'static>> {
    our_crates().into_iter().flat_map(names_of).collect()
}

fn names_of(krate: &'static Package) -> impl Iterator<Item = Named<'static>> {
    krate.dependencies.iter().map(|dependency| Named {
        krate: &krate.name,
        dependency: &dependency.name,
    })
}

fn is_ours(package: &str) -> bool {
    package == TOOLING || our_crates().iter().any(|krate| krate.name == package)
}

fn is_driver(package: &str) -> bool {
    package.starts_with(DRIVER_PREFIX)
}

fn is_feature(package: &str) -> bool {
    package.starts_with(FEATURE_PREFIX)
}

fn is_shell(package: &str) -> bool {
    package == APP || package == WORKER
}

fn is_gpui(package: &str) -> bool {
    package == "gpui" || package.starts_with("gpui_") || package.starts_with("gpui-")
}

fn covers(library: &Library, package: &str) -> bool {
    match library {
        Library::Package(name) => package == *name,
        Library::GpuiFamily => is_gpui(package),
    }
}

fn chain_to_banned(krate: &'static Package, banned: &impl Fn(&str) -> bool) -> Option<String> {
    let linked = linked_into(&krate.id);
    let found = linked
        .iter()
        .find(|link| banned(&WORKSPACE[link.package].name))?;
    let chain = chain_from(&krate.id, found, &linked);
    Some(format!(
        "{} links {} ({})",
        krate.name,
        WORKSPACE[found.package].name,
        chain.join(" -> ")
    ))
}

fn linked_into(start: &'static PackageId) -> Vec<Linked<'static>> {
    let mut linked: Vec<Linked<'static>> = Vec::new();
    let mut unread = VecDeque::from([start]);
    while let Some(package) = unread.pop_front() {
        for dependency in linked_dependencies(package) {
            let is_new =
                dependency != start && linked.iter().all(|link| link.package != dependency);
            if is_new {
                linked.push(Linked {
                    package: dependency,
                    brought_by: package,
                });
                unread.push_back(dependency);
            }
        }
    }
    linked
}

fn linked_dependencies(package: &'static PackageId) -> Vec<&'static PackageId> {
    let is_proc_macro = WORKSPACE[package]
        .targets
        .iter()
        .any(|target| target.is_proc_macro());
    if is_proc_macro {
        return Vec::new();
    }
    let resolve = WORKSPACE
        .resolve
        .as_ref()
        .expect("cargo metadata ran with dependencies");
    let node = resolve
        .nodes
        .iter()
        .find(|node| node.id == *package)
        .expect("every package has a node in the resolved graph");
    node.deps
        .iter()
        .filter(|dep| is_normal(dep))
        .map(|dep| &dep.pkg)
        .collect()
}

fn is_normal(dep: &NodeDep) -> bool {
    dep.dep_kinds
        .iter()
        .any(|kind| kind.kind == DependencyKind::Normal)
}

fn chain_from<'a>(start: &PackageId, found: &Linked<'a>, linked: &[Linked<'a>]) -> Vec<&'a str> {
    let mut chain = vec![WORKSPACE[found.package].name.as_str()];
    let mut brought_by = found.brought_by;
    while brought_by != start {
        chain.push(WORKSPACE[brought_by].name.as_str());
        brought_by = linked
            .iter()
            .find(|link| link.package == brought_by)
            .expect("every linked package but the start was brought by another")
            .brought_by;
    }
    chain.push(WORKSPACE[start].name.as_str());
    chain.reverse();
    chain
}
