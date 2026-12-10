//! archify-delta: Computes visual diff states (Added, Removed, Modified, Unchanged)
//! between two architectural revisions or commit graphs.

use archify_bridge::GraftToArchifyBridge;
use archify_ir::{
    ArchitectureDiagram, Component, DeltaComponent, DeltaConnection, DeltaDiagram, DiagramMeta,
    DiffStatus,
};
use graft_model::CodeGraph;
use std::collections::{HashMap, HashSet};

pub struct DeltaEngine;

impl DeltaEngine {
    /// Compares two architecture diagrams and produces a DeltaDiagram with visual statuses
    pub fn compute_delta(
        before: &ArchitectureDiagram,
        after: &ArchitectureDiagram,
    ) -> DeltaDiagram {
        let before_comps: HashMap<&str, &Component> = before
            .components
            .iter()
            .map(|c| (c.id.as_str(), c))
            .collect();
        let after_comps: HashMap<&str, &Component> = after
            .components
            .iter()
            .map(|c| (c.id.as_str(), c))
            .collect();

        let mut delta_components = Vec::new();

        // 1. Check components in 'after' (Added, Modified, or Unchanged)
        for comp in &after.components {
            if let Some(old) = before_comps.get(comp.id.as_str()) {
                let is_modified = old.label != comp.label
                    || old.role != comp.role
                    || old.sublabel != comp.sublabel;
                let status = if is_modified {
                    DiffStatus::Modified
                } else {
                    DiffStatus::Unchanged
                };
                delta_components.push(DeltaComponent {
                    component: (*comp).clone(),
                    status,
                });
            } else {
                delta_components.push(DeltaComponent {
                    component: (*comp).clone(),
                    status: DiffStatus::Added,
                });
            }
        }

        // 2. Check components only in 'before' (Removed)
        for comp in &before.components {
            if !after_comps.contains_key(comp.id.as_str()) {
                delta_components.push(DeltaComponent {
                    component: (*comp).clone(),
                    status: DiffStatus::Removed,
                });
            }
        }

        // 3. Check connections
        let after_conns: HashSet<(&str, &str)> = after
            .connections
            .iter()
            .map(|c| (c.from.as_str(), c.to.as_str()))
            .collect();

        let before_conns: HashMap<(&str, &str), _> = before
            .connections
            .iter()
            .map(|connection| {
                (
                    (connection.from.as_str(), connection.to.as_str()),
                    connection,
                )
            })
            .collect();
        let mut delta_connections = Vec::new();

        for conn in &after.connections {
            let key = (conn.from.as_str(), conn.to.as_str());
            let status = before_conns.get(&key).map_or(DiffStatus::Added, |old| {
                if old.label != conn.label || old.line_style != conn.line_style {
                    DiffStatus::Modified
                } else {
                    DiffStatus::Unchanged
                }
            });
            delta_connections.push(DeltaConnection {
                connection: conn.clone(),
                status,
            });
        }

        for conn in &before.connections {
            let key = (conn.from.as_str(), conn.to.as_str());
            if !after_conns.contains(&key) {
                delta_connections.push(DeltaConnection {
                    connection: conn.clone(),
                    status: DiffStatus::Removed,
                });
            }
        }

        DeltaDiagram {
            meta: DiagramMeta {
                title: format!("Δ Delta: {}", after.meta.title),
                subtitle: Some("Automated Architectural Diff Analysis".to_string()),
                locale: after.meta.locale.clone(),
                visual_preset: after.meta.visual_preset,
            },
            components: delta_components,
            connections: delta_connections,
        }
    }

    /// Compares two AST code graphs directly and produces a DeltaDiagram
    pub fn compute_graph_delta(
        before_graph: &CodeGraph,
        after_graph: &CodeGraph,
        title: &str,
        locale: &str,
    ) -> DeltaDiagram {
        let before_diag = GraftToArchifyBridge::compile(before_graph, title, locale);
        let after_diag = GraftToArchifyBridge::compile(after_graph, title, locale);
        Self::compute_delta(&before_diag, &after_diag)
    }

    /// Computes a delta for two already-indexed repository snapshots.
    pub fn compute_snapshot_delta(
        before_graph: &CodeGraph,
        after_graph: &CodeGraph,
        title: &str,
        locale: &str,
    ) -> DeltaDiagram {
        let before_diag = GraftToArchifyBridge::compile_snapshot(before_graph, title, locale);
        let after_diag = GraftToArchifyBridge::compile_snapshot(after_graph, title, locale);
        Self::compute_delta(&before_diag, &after_diag)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use archify_ir::{Connection, DiagramMeta, SemanticRole, VisualPreset};

    #[test]
    fn test_delta_detection_added_removed_modified() {
        let meta = DiagramMeta {
            title: "Test".to_string(),
            subtitle: None,
            locale: "en".to_string(),
            visual_preset: VisualPreset::SignalFlow,
        };

        let before = ArchitectureDiagram {
            meta: meta.clone(),
            components: vec![
                Component {
                    id: "a".into(),
                    label: "Worker".into(),
                    sublabel: None,
                    role: SemanticRole::Backend,
                    x: 0.0,
                    y: 0.0,
                    width: 100.0,
                    height: 50.0,
                },
                Component {
                    id: "b".into(),
                    label: "Database".into(),
                    sublabel: None,
                    role: SemanticRole::Database,
                    x: 0.0,
                    y: 0.0,
                    width: 100.0,
                    height: 50.0,
                },
            ],
            connections: vec![Connection {
                from: "a".into(),
                to: "b".into(),
                label: None,
                line_style: "default".into(),
            }],
            regions: vec![],
            story_beats: vec![],
        };

        let after = ArchitectureDiagram {
            meta,
            components: vec![
                // "a" modified role to Cloud
                Component {
                    id: "a".into(),
                    label: "Worker".into(),
                    sublabel: None,
                    role: SemanticRole::Cloud,
                    x: 0.0,
                    y: 0.0,
                    width: 100.0,
                    height: 50.0,
                },
                // "b" is removed
                // "c" is added
                Component {
                    id: "c".into(),
                    label: "Redis".into(),
                    sublabel: None,
                    role: SemanticRole::Database,
                    x: 0.0,
                    y: 0.0,
                    width: 100.0,
                    height: 50.0,
                },
            ],
            connections: vec![Connection {
                from: "a".into(),
                to: "c".into(),
                label: None,
                line_style: "default".into(),
            }],
            regions: vec![],
            story_beats: vec![],
        };

        let delta = DeltaEngine::compute_delta(&before, &after);

        let a_status = delta
            .components
            .iter()
            .find(|c| c.component.id == "a")
            .map(|c| c.status);
        let b_status = delta
            .components
            .iter()
            .find(|c| c.component.id == "b")
            .map(|c| c.status);
        let c_status = delta
            .components
            .iter()
            .find(|c| c.component.id == "c")
            .map(|c| c.status);

        assert_eq!(a_status, Some(DiffStatus::Modified));
        assert_eq!(b_status, Some(DiffStatus::Removed));
        assert_eq!(c_status, Some(DiffStatus::Added));

        assert_eq!(delta.connections.len(), 2);
    }

    #[test]
    fn snapshot_delta_keeps_modules_beyond_the_normal_projection_cap() {
        fn graph(count: usize) -> CodeGraph {
            let mut graph = CodeGraph::new();
            for i in 0..count {
                let path = format!("snapshot/src/module_{i:02}.rs");
                graph.add_node(graft_model::NodeV1 {
                    id: format!("file:{path}"),
                    path,
                    name: format!("module_{i:02}.rs"),
                    kind: graft_model::NodeKind::File,
                    span: None,
                    search_body: String::new(),
                    file_residual: String::new(),
                });
            }
            graph
        }

        let before = graph(39);
        let after = graph(40);
        let delta = DeltaEngine::compute_snapshot_delta(&before, &after, "t", "en");
        assert_eq!(delta.components.len(), 40);
        assert_eq!(
            delta
                .components
                .iter()
                .filter(|component| component.status == DiffStatus::Added)
                .count(),
            1
        );
    }

    #[test]
    fn snapshot_delta_detects_cargo_optional_and_root_lib_metadata() {
        fn graph(optional: bool, has_lib: bool) -> CodeGraph {
            let mut graph = CodeGraph::new();
            for (name, dir, deps) in [
                (
                    "app",
                    "snapshot/app",
                    if optional {
                        "cargo:dep|n|dep|1|0|../dep"
                    } else {
                        "cargo:dep|n|dep|0|0|../dep"
                    },
                ),
                ("dep", "snapshot/dep", ""),
            ] {
                let manifest_path = format!("{dir}/Cargo.toml");
                graph.add_node(graft_model::NodeV1 {
                    id: format!("file:{manifest_path}"),
                    path: manifest_path.clone(),
                    name: "Cargo.toml".into(),
                    kind: graft_model::NodeKind::File,
                    span: None,
                    search_body: String::new(),
                    file_residual: String::new(),
                });
                let mut specs = vec![format!("cargo:pkg|{name}")];
                if name == "app" {
                    specs.push(deps.into());
                }
                graph.imports.insert(format!("file:{manifest_path}"), specs);
                if name == "app" || has_lib {
                    let file = if name == "app" && !has_lib {
                        "main.rs"
                    } else {
                        "lib.rs"
                    };
                    let path = format!("{dir}/src/{file}");
                    graph.add_node(graft_model::NodeV1 {
                        id: format!("file:{path}"),
                        path,
                        name: file.into(),
                        kind: graft_model::NodeKind::File,
                        span: None,
                        search_body: String::new(),
                        file_residual: String::new(),
                    });
                }
            }
            graph
        }

        let before = graph(true, false);
        let after = graph(false, false);
        let delta = DeltaEngine::compute_snapshot_delta(&before, &after, "t", "en");
        assert_eq!(delta.connections.len(), 1);
        assert_eq!(delta.connections[0].status, DiffStatus::Modified);
        let app = delta
            .components
            .iter()
            .find(|c| c.component.id == "app")
            .unwrap();
        assert_eq!(app.status, DiffStatus::Unchanged);

        let before_root = graph(false, false);
        let after_root = graph(false, true);
        let root_delta = DeltaEngine::compute_snapshot_delta(&before_root, &after_root, "t", "en");
        assert!(root_delta
            .components
            .iter()
            .any(|component| component.component.id == "app"
                && component.status == DiffStatus::Modified));
    }

    #[test]
    fn endpoint_metadata_changes_are_modified_not_added_or_removed() {
        let before = ArchitectureDiagram {
            meta: DiagramMeta {
                title: "t".into(),
                subtitle: None,
                locale: "en".into(),
                visual_preset: VisualPreset::SignalFlow,
            },
            components: vec![
                Component {
                    id: "a".into(),
                    label: "A".into(),
                    sublabel: None,
                    role: SemanticRole::Backend,
                    x: 0.0,
                    y: 0.0,
                    width: 10.0,
                    height: 10.0,
                },
                Component {
                    id: "b".into(),
                    label: "B".into(),
                    sublabel: None,
                    role: SemanticRole::Backend,
                    x: 0.0,
                    y: 0.0,
                    width: 10.0,
                    height: 10.0,
                },
            ],
            connections: vec![Connection {
                from: "a".into(),
                to: "b".into(),
                label: Some("uses ×1".into()),
                line_style: "dashed".into(),
            }],
            regions: vec![],
            story_beats: vec![],
        };
        let mut after = before.clone();
        after.components[0].sublabel = Some("optional dependency".into());
        after.connections[0].label = Some("uses ×2".into());
        after.connections[0].line_style = "animated".into();

        let delta = DeltaEngine::compute_delta(&before, &after);
        assert_eq!(
            delta
                .components
                .iter()
                .map(|c| (c.component.id.as_str(), c.status))
                .collect::<Vec<_>>(),
            [("a", DiffStatus::Modified), ("b", DiffStatus::Unchanged)]
        );
        assert_eq!(delta.connections.len(), 1);
        assert_eq!(delta.connections[0].status, DiffStatus::Modified);
    }
}
