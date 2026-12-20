/// Shader stems the replacement pack no longer ships.
///
/// VODKA keeps this list beside the layer (`crates/larp-gpu/src/retired_shaders.rs`)
/// and the launcher reads it from there. AURA's tree has no such file: its pack
/// ships every shader it has, so nothing is retired and the list is empty here.
const RETIRED: &[&str] = &[];
