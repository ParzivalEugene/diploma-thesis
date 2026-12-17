use road_graph::{Coords, NodeId};

use crate::osm::{RawArc, RawRoadNetwork, RoadClass};

/// Дуга графа после выделения наибольшей SCC и сжатия 2-валентных узлов кривизны.
#[derive(Debug, Clone)]
pub struct CompressedArc {
    pub from: NodeId,
    pub to: NodeId,
    pub road_class: RoadClass,
    pub length_m: f64,
    pub free_travel_ms: f64,
    pub geometry: Vec<Coords>,
}

/// Граф перекрёстков и точек разветвления с полилиниями геометрии дуг.
#[derive(Debug, Clone)]
pub struct CompressedNetwork {
    pub coords: Vec<Coords>,
    pub arcs: Vec<CompressedArc>,
}

/// Выделяет наибольшую сильно связную компоненту итеративным алгоритмом Тарьяна.
///
/// При равенстве размеров выбирается компонента с наименьшим минимальным исходным индексом вершины.
pub fn extract_largest_scc(raw: &RawRoadNetwork) -> RawRoadNetwork {
    let n = raw.coords.len();
    if n == 0 || raw.arcs.is_empty() {
        return RawRoadNetwork {
            coords: Vec::new(),
            arcs: Vec::new(),
        };
    }

    let (first_out, out_head) = build_forward_csr(n, &raw.arcs);
    let comp_of = tarjan_scc_iterative(n, &first_out, &out_head);

    let mut comp_sizes: Vec<usize> = Vec::new();
    let mut comp_min_node: Vec<usize> = Vec::new();
    for (node, &cid) in comp_of.iter().enumerate() {
        let idx = cid as usize;
        if idx >= comp_sizes.len() {
            comp_sizes.resize(idx + 1, 0);
            comp_min_node.resize(idx + 1, usize::MAX);
        }
        comp_sizes[idx] += 1;
        if node < comp_min_node[idx] {
            comp_min_node[idx] = node;
        }
    }

    let mut best_comp = 0_usize;
    for cid in 1..comp_sizes.len() {
        let better_size = comp_sizes[cid] > comp_sizes[best_comp];
        let tie_smaller_node = comp_sizes[cid] == comp_sizes[best_comp]
            && comp_min_node[cid] < comp_min_node[best_comp];
        if better_size || tie_smaller_node {
            best_comp = cid;
        }
    }

    let mut remap: Vec<Option<NodeId>> = vec![None; n];
    let mut coords: Vec<Coords> = Vec::with_capacity(comp_sizes[best_comp]);
    for (node, &cid) in comp_of.iter().enumerate() {
        if cid as usize == best_comp {
            let new_id =
                NodeId::new(u32::try_from(coords.len()).expect("число вершин SCC умещается в u32"));
            remap[node] = Some(new_id);
            coords.push(raw.coords[node]);
        }
    }

    let mut arcs: Vec<RawArc> = Vec::new();
    for &arc in &raw.arcs {
        if let (Some(from), Some(to)) = (remap[arc.from.as_usize()], remap[arc.to.as_usize()]) {
            arcs.push(RawArc {
                from,
                to,
                road_class: arc.road_class,
                length_m: arc.length_m,
                free_travel_ms: arc.free_travel_ms,
            });
        }
    }

    RawRoadNetwork { coords, arcs }
}

/// Сжимает 2-валентные промежуточные узлы кривизны в единые дуги, сохраняя полные полилинии.
///
/// Возвращаемые дуги отсортированы по возрастанию `from`, чтобы их порядок совпадал
/// с назначением `ArcId` внутри `RoadGraph::build`.
pub fn compress_two_valent(network: &RawRoadNetwork) -> CompressedNetwork {
    let n = network.coords.len();
    if n == 0 || network.arcs.is_empty() {
        return CompressedNetwork {
            coords: Vec::new(),
            arcs: Vec::new(),
        };
    }

    let mut out_arcs: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut in_arcs: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (arc_idx, arc) in network.arcs.iter().enumerate() {
        out_arcs[arc.from.as_usize()].push(arc_idx);
        in_arcs[arc.to.as_usize()].push(arc_idx);
    }

    let mut is_pass_through = vec![false; n];
    for v in 0..n {
        is_pass_through[v] = detect_pass_through(v, &in_arcs[v], &out_arcs[v], &network.arcs);
    }

    promote_self_loop_anchors(&mut is_pass_through, &out_arcs, &network.arcs);
    promote_anchorless_cycles(&mut is_pass_through, &out_arcs, &network.arcs);

    let mut anchor_remap: Vec<Option<NodeId>> = vec![None; n];
    let mut coords: Vec<Coords> = Vec::new();
    for v in 0..n {
        if !is_pass_through[v] && (!out_arcs[v].is_empty() || !in_arcs[v].is_empty()) {
            let id = NodeId::new(
                u32::try_from(coords.len()).expect("число перекрёстков умещается в u32"),
            );
            anchor_remap[v] = Some(id);
            coords.push(network.coords[v]);
        }
    }

    let mut arcs: Vec<CompressedArc> = Vec::new();
    for start in 0..n {
        let Some(from_anchor) = anchor_remap[start] else {
            continue;
        };
        for &first_arc_idx in &out_arcs[start] {
            let first = network.arcs[first_arc_idx];
            let mut geometry = vec![network.coords[start]];
            let mut length_m = first.length_m;
            let mut free_travel_ms = first.free_travel_ms;
            let mut prev = start;
            let mut curr = first.to.as_usize();
            geometry.push(network.coords[curr]);

            while is_pass_through[curr] {
                let next_arc_idx = next_chain_arc(prev, &out_arcs[curr], &network.arcs);
                let next_arc = network.arcs[next_arc_idx];
                length_m += next_arc.length_m;
                free_travel_ms += next_arc.free_travel_ms;
                prev = curr;
                curr = next_arc.to.as_usize();
                geometry.push(network.coords[curr]);
            }

            let to_anchor = anchor_remap[curr].expect("цепочка всегда завершается в перекрёстке");
            arcs.push(CompressedArc {
                from: from_anchor,
                to: to_anchor,
                road_class: first.road_class,
                length_m,
                free_travel_ms,
                geometry,
            });
        }
    }

    CompressedNetwork { coords, arcs }
}

fn build_forward_csr(node_count: usize, arcs: &[RawArc]) -> (Vec<u32>, Vec<u32>) {
    let mut degrees = vec![0_u32; node_count];
    for arc in arcs {
        degrees[arc.from.as_usize()] += 1;
    }
    let mut first_out = Vec::with_capacity(node_count + 1);
    let mut acc = 0_u32;
    first_out.push(0);
    for &deg in &degrees {
        acc += deg;
        first_out.push(acc);
    }
    let mut cursor = first_out[..node_count].to_vec();
    let mut head = vec![0_u32; arcs.len()];
    for arc in arcs {
        let u = arc.from.as_usize();
        let pos = cursor[u] as usize;
        cursor[u] += 1;
        head[pos] = arc.to.as_u32();
    }
    (first_out, head)
}

fn tarjan_scc_iterative(node_count: usize, first_out: &[u32], head: &[u32]) -> Vec<u32> {
    let mut index_counter = 0_u32;
    let mut comp_counter = 0_u32;
    let mut indices = vec![u32::MAX; node_count];
    let mut lowlink = vec![0_u32; node_count];
    let mut on_stack = vec![false; node_count];
    let mut tarjan_stack: Vec<u32> = Vec::new();
    let mut comp_of = vec![u32::MAX; node_count];
    let mut call_stack: Vec<(u32, usize)> = Vec::new();

    for start in 0..node_count {
        if indices[start] != u32::MAX {
            continue;
        }
        let start_u32 = u32::try_from(start).expect("число вершин умещается в u32");
        indices[start] = index_counter;
        lowlink[start] = index_counter;
        index_counter += 1;
        on_stack[start] = true;
        tarjan_stack.push(start_u32);
        call_stack.push((start_u32, first_out[start] as usize));

        while let Some((v_u32, edge_pos)) = call_stack.last_mut() {
            let v = *v_u32 as usize;
            let end = first_out[v + 1] as usize;
            if *edge_pos < end {
                let w_u32 = head[*edge_pos];
                let w = w_u32 as usize;
                *edge_pos += 1;
                if indices[w] == u32::MAX {
                    indices[w] = index_counter;
                    lowlink[w] = index_counter;
                    index_counter += 1;
                    on_stack[w] = true;
                    tarjan_stack.push(w_u32);
                    call_stack.push((w_u32, first_out[w] as usize));
                } else if on_stack[w] && indices[w] < lowlink[v] {
                    lowlink[v] = indices[w];
                }
            } else {
                call_stack.pop();
                if let Some(&(parent_u32, _)) = call_stack.last() {
                    let parent = parent_u32 as usize;
                    if lowlink[v] < lowlink[parent] {
                        lowlink[parent] = lowlink[v];
                    }
                }
                if lowlink[v] == indices[v] {
                    let cid = comp_counter;
                    comp_counter += 1;
                    while let Some(member_u32) = tarjan_stack.pop() {
                        let member = member_u32 as usize;
                        on_stack[member] = false;
                        comp_of[member] = cid;
                        if member == v {
                            break;
                        }
                    }
                }
            }
        }
    }

    comp_of
}

fn detect_pass_through(
    node: usize,
    in_list: &[usize],
    out_list: &[usize],
    arcs: &[RawArc],
) -> bool {
    let v = NodeId::new(u32::try_from(node).expect("индекс вершины умещается в u32"));
    if in_list.len() == 1 && out_list.len() == 1 {
        let incoming = arcs[in_list[0]];
        let outgoing = arcs[out_list[0]];
        return incoming.from != v
            && outgoing.to != v
            && incoming.from != outgoing.to
            && incoming.road_class == outgoing.road_class;
    }
    if in_list.len() == 2 && out_list.len() == 2 {
        let in0 = arcs[in_list[0]];
        let in1 = arcs[in_list[1]];
        let out0 = arcs[out_list[0]];
        let out1 = arcs[out_list[1]];
        if in0.from == v || in1.from == v || in0.from == in1.from {
            return false;
        }
        if out0.to == v || out1.to == v || out0.to == out1.to {
            return false;
        }
        let same_pair = (in0.from == out0.to && in1.from == out1.to)
            || (in0.from == out1.to && in1.from == out0.to);
        if !same_pair {
            return false;
        }
        return if in0.from == out0.to {
            in0.road_class == out1.road_class && in1.road_class == out0.road_class
        } else {
            in0.road_class == out0.road_class && in1.road_class == out1.road_class
        };
    }
    false
}

fn next_chain_arc(prev: usize, out_list: &[usize], arcs: &[RawArc]) -> usize {
    if out_list.len() == 1 {
        return out_list[0];
    }
    let prev_id = NodeId::new(u32::try_from(prev).expect("индекс вершины умещается в u32"));
    if arcs[out_list[0]].to == prev_id {
        out_list[1]
    } else {
        out_list[0]
    }
}

fn promote_self_loop_anchors(
    is_pass_through: &mut [bool],
    out_arcs: &[Vec<usize>],
    arcs: &[RawArc],
) {
    for start in 0..is_pass_through.len() {
        if is_pass_through[start] {
            continue;
        }
        for &first_arc_idx in &out_arcs[start] {
            let mut prev = start;
            let mut curr = arcs[first_arc_idx].to.as_usize();
            let mut visited: Vec<usize> = Vec::new();
            while is_pass_through[curr] {
                visited.push(curr);
                let next_arc_idx = next_chain_arc(prev, &out_arcs[curr], arcs);
                prev = curr;
                curr = arcs[next_arc_idx].to.as_usize();
            }
            if curr == start && !visited.is_empty() {
                let midpoint = visited[visited.len() / 2];
                is_pass_through[midpoint] = false;
            }
        }
    }
}

fn promote_anchorless_cycles(
    is_pass_through: &mut [bool],
    out_arcs: &[Vec<usize>],
    arcs: &[RawArc],
) {
    let mut visited_from_anchor = vec![false; is_pass_through.len()];
    for start in 0..is_pass_through.len() {
        if is_pass_through[start] {
            continue;
        }
        visited_from_anchor[start] = true;
        for &first_arc_idx in &out_arcs[start] {
            let mut prev = start;
            let mut curr = arcs[first_arc_idx].to.as_usize();
            while is_pass_through[curr] {
                visited_from_anchor[curr] = true;
                let next_arc_idx = next_chain_arc(prev, &out_arcs[curr], arcs);
                prev = curr;
                curr = arcs[next_arc_idx].to.as_usize();
            }
        }
    }

    for node in 0..is_pass_through.len() {
        if !is_pass_through[node] || visited_from_anchor[node] || out_arcs[node].is_empty() {
            continue;
        }
        let mut cycle: Vec<usize> = vec![node];
        let mut prev = node;
        let mut curr = arcs[out_arcs[node][0]].to.as_usize();
        while curr != node && is_pass_through[curr] && !visited_from_anchor[curr] {
            cycle.push(curr);
            let next_arc_idx = next_chain_arc(prev, &out_arcs[curr], arcs);
            prev = curr;
            curr = arcs[next_arc_idx].to.as_usize();
        }
        for &member in &cycle {
            visited_from_anchor[member] = true;
        }
        is_pass_through[cycle[0]] = false;
        if cycle.len() >= 2 {
            is_pass_through[cycle[cycle.len() / 2]] = false;
        }
    }
}
