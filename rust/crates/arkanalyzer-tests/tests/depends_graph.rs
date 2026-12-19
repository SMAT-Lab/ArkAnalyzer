// Copyright (c) 2026 Huawei Device Co., Ltd.
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

use arkanalyzer_core::graph::depends_graph::DependsGraph;

#[derive(Clone, Debug)]
#[expect(dead_code, reason = "the payload mirrors the TypeScript fixture")]
struct Package {
    name: String,
}

#[derive(Clone, Debug)]
#[expect(dead_code, reason = "the edge attribute mirrors the TypeScript fixture")]
struct EdgeAttr {
    kind: u32,
}

fn package(name: &str) -> Package {
    Package { name: name.to_string() }
}

const CASE1_EXPECT: &str = "digraph \"DependsGraph\" {\n\n\tlabel=\"DependsGraph\";\n\n\tNode0 [shape=recode,shape=box,label=\"entry\"];\n\tNode0 -> Node1[color=black]\n\tNode0 -> Node2[color=black]\n\tNode1 [shape=recode,shape=box,label=\"ohos\"];\n\tNode2 [shape=recode,shape=box,label=\"hms\"];\n}";

fn case1_graph() -> DependsGraph<Package, EdgeAttr> {
    let mut graph: DependsGraph<Package, EdgeAttr> = DependsGraph::new();
    let entry = graph.add_deps_node("entry", package("entry"));
    let ohos = graph.add_deps_node("ohos", package("ohos"));
    let hms = graph.add_deps_node("hms", package("hms"));
    graph.add_edge(entry, ohos, EdgeAttr { kind: 0 });
    graph.add_edge(entry, hms, EdgeAttr { kind: 0 });
    graph
}

#[test]
fn graph_renders_the_typescript_dot_expectation() {
    let graph = case1_graph();
    assert_eq!(graph.dump_dot(), CASE1_EXPECT);
}

#[test]
fn graph_tracks_nodes_edges_and_adjacency() {
    let graph = case1_graph();
    assert_eq!(graph.node_count(), 3);
    assert_eq!(graph.edge_count(), 2);
    assert_eq!(graph.get_succ_ids(0), vec![1, 2]);
    assert_eq!(graph.get_pred_ids(1), vec![0]);
    assert!(graph.has_edge(0, 2));
    assert!(!graph.has_edge(2, 0));
    assert_eq!(graph.get_node(1).map(|(name, _)| name.as_str()), Some("ohos"));
}

#[test]
fn graph_reports_topological_order_and_cycles() {
    let graph = case1_graph();
    assert_eq!(graph.get_topo_order(), Some(vec![0, 1, 2]));
    assert!(!graph.has_cycle());
    let mut cyclic: DependsGraph<Package, EdgeAttr> = DependsGraph::new();
    let first = cyclic.add_deps_node("a", package("a"));
    let second = cyclic.add_deps_node("b", package("b"));
    cyclic.add_edge(first, second, EdgeAttr { kind: 0 });
    cyclic.add_edge(second, first, EdgeAttr { kind: 0 });
    assert!(cyclic.has_cycle());
    assert_eq!(cyclic.get_topo_order(), None);
    assert_eq!(cyclic.get_scc_groups().len(), 1);
}
