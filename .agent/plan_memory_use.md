I’ll trace what stays in memory after loading, what gets duplicated when the grid opens, and what survives when it closes. I’ll separate what the source proves from what needs a runtime measurement.

Yes! I've traced the asset lifecycle through discovery, XML parsing, the model catalogue, geometry caching and Bevy's render asset extraction. There are several opportunities to reduce memory consumption, including one particularly promising improvement that requires very little code.

**The biggest identifiable culprit is the CPU-side retention of geometry that has already been uploaded to the GPU.**

## 1. Where is the memory going?

Using our previous benchmark measurements of 267 models containing 562,443 voxels collectively, we can calculate a reasonable breakdown.

| Data | Estimated memory | Retention |
|---|---:|---|
| Parsed voxel points | 17.2 MiB minimum | Entire session |
| Billboard vertex positions | 25.7 MiB | Geometry cache |
| Billboard point indices | 8.6 MiB | Geometry cache |
| Billboard quad corners | 17.2 MiB | Geometry cache |
| Triangle indices | 12.9 MiB | Geometry cache |
| Shader storage buffers | 17.2 MiB | Geometry cache |
| Animation particle positions | 0.58 MiB | Entire session |
| Bone uniforms and skeletons | ~1 MiB | While spawned |
| **Identified application data** | **~100 MiB** | |

These figures exclude allocation overhead, spare vector capacity, temporary extraction copies, Bevy itself, graphics drivers and GPU memory.

They're also representative of having visited LAB BENCH at least once, which populates the entire geometry cache.

## 2. High priority — Release CPU geometry after GPU upload

In [mesh.rs](src/plugins/voxel_anim/mesh.rs), we currently create meshes with:

```rust
let mut mesh = Mesh::new(
    PrimitiveTopology::TriangleList,
    RenderAssetUsages::default(),
);
```

I've checked the installed Bevy 0.20.1 source. The default expands to:

```rust
RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD
```

This means Bevy retains the original mesh data on the CPU after uploading it to the GPU.

Our immutable geometry doesn't appear to require subsequent CPU access. We already calculate our own animation-aware bounding boxes independently.

We could change this to:

```rust
let mut mesh = Mesh::new(
    PrimitiveTopology::TriangleList,
    RenderAssetUsages::RENDER_WORLD,
);
```

The same applies to our shader storage buffers.

Currently:

```rust
ShaderBuffer::from(gpu_points)
```

Proposed:

```rust
ShaderBuffer::new(
    gpu_points,
    RenderAssetUsages::RENDER_WORLD,
)
```

I've also verified that Bevy's mesh and shader buffer implementations support extracting their underlying data this way.

**Potential saving of approximately 81.5 MiB of CPU-side geometry once the entire catalogue has been rendered.** This should also reduce temporary cloning during asset extraction.

We would need to verify that cached handles remain reusable across repeated grid toggles and that no downstream systems attempt to access extracted mesh data.

## 3. High priority — Redundant billboard vertex data

There's another interesting issue in [mesh.rs](src/plugins/voxel_anim/mesh.rs).

```rust
let positions = vec![[0.0_f32; 3]; n * 4];
```

We're allocating **25.7 MiB of zeroes** across the complete catalogue.

The shader doesn't actually consume these positions. It reads the voxel's real position from the storage buffer.

Our current geometry layout costs:

| Attribute | Bytes per voxel |
|---|---:|
| Placeholder positions | 48 |
| Point indices | 16 |
| Quad corners | 32 |
| Triangle indices | 24 |
| Storage buffer record | 32 |
| **Total** | **152** |

There are opportunities to eliminate or compress several of these attributes.

We could encode the point index and corner number into a single `u32`, for example:

```rust
let packed_index = (point_index << 2) | corner_index;
```

And decode it in WESL:

```wgsl
let point_index = in.packed_index >> 2u;
let corner_index = in.packed_index & 3u;
```

We could also use `U16` triangle indices for models containing at most 16,384 voxels.

Importantly, this retains explicit model-local point indices. We should avoid reintroducing the `vertex_index` problem that previously caused characters to disappear.

Removing placeholder positions would require checking Bevy's mesh pipeline assumptions first.

## 4. XML loading — Actually pretty good already

I specifically investigated your suspicion about retaining XML data.

### Raw XML strings

In [loaders.rs](src/assets/loaders.rs):

```rust
let xml = read_xml(reader).await?;
```

These strings are local variables and are dropped when loading finishes.

Additionally:

```rust
String::from_utf8(bytes)
```

reuses the underlying byte allocation when decoding succeeds.

### Intermediate XML structures

In [model.rs](src/parsing/model.rs) and [animation.rs](src/parsing/animation.rs), the deserialised XML structures are temporary and released after conversion.

### External asset conversion

In [catalog.rs](src/plugins/viewer/catalog.rs):

```rust
match external_assets.remove(handle.id()) {
    Some(RwrXmlAsset::Model(model)) => {
        catalog.models.push((name, models.add(model)));
    }
```

This is particularly good. We remove the intermediate asset and transfer ownership into the final asset collection.

**I found no evidence that we permanently retain the external XML strings or duplicate the parsed catalogue during conversion.**

There is, however, some unnecessary disk reading. Discovery reads XML files to identify candidates, then the asset loader reads them again. Improving that would primarily benefit startup time and transient allocations.

## 5. Medium priority — Excess vector capacity

In [model.rs](src/parsing/model.rs#L135):

```rust
let mut points = Vec::new();
```

We then push thousands of voxels individually.

Rust progressively increases the vector's capacity as it grows. A model containing 2,268 points could end up with capacity for 4,096.

We already know the maximum required length from the XML.

```rust
let mut points = Vec::with_capacity(voxels.len());
```

This would reduce allocation churn and retained unused capacity across all 267 models.

We could also consider storing immutable point collections as:

```rust
pub points: Box<[VoxelPoint]>,
```

That would make their immutable, fixed-length nature explicit.

**Potential saving of several MiB**, depending on the actual distribution of vector capacities.

## 6. Medium priority — Retaining processed voxel points

Our [VoxelModelAsset](src/assets/mod.rs) retains:

```rust
pub points: Vec<VoxelPoint>,
```

These are used to generate:

- Billboard meshes.
- GPU storage buffers.
- Bone bounding boxes.

Once all three have been generated and cached, the original points appear to have very little remaining purpose in the viewer.

The animation system uses the skeleton and bind-pose information independently.

We could eventually separate the model into immutable geometry and animation metadata, allowing us to discard the source points after GPU preparation.

However, this requires careful consideration of cache invalidation, asset reloading and GPU resource recovery.

**Potential additional saving of 17.2 MiB or more** once the entire catalogue is cached.

## 7. Are we cloning too much?

I checked the obvious candidates.

| Operation | Assessment |
|---|---|
| `model_handle.clone()` | Cheap shared handle |
| `animation_handle.clone()` | Cheap shared handle |
| `geometry.mesh.clone()` | Cheap shared handle |
| `geometry.points.clone()` | Cheap shared handle |
| `CachedVoxelGeometry::clone()` | Handles and bounding data |
| `AnimationPlayer::clone()` | Small allocation for clip name |
| XML asset conversion | Ownership transfer |
| Bevy default render asset extraction | Potentially expensive deep copies |

Our own explicit `.clone()` calls are generally sensible. The more expensive cloning occurs implicitly inside Bevy's render asset extraction.

## 8. What about the remaining ~400 MB?

This is where I'd like to measure rather than speculate.

I checked the compiled binaries in your workspace:

| Binary | File size |
|---|---:|
| Debug `animatrwr.exe` | 3.4 MiB |
| Debug `bevy_dylib.dll` | 104.0 MiB |
| Release `animatrwr.exe` | 68.3 MiB |

Binary size doesn't directly translate into resident memory, but Bevy, WGPU, Vulkan, graphics drivers, shader compilation, render targets, font atlases and allocator behaviour all contribute to the process footprint.

There's also an important distinction between memory that Rust has freed and memory that the allocator has subsequently returned to Windows.

We cannot reliably account for the entire 500 MB from static source inspection alone.

## Recommended order of improvements

| Priority | Improvement | Potential saving | Risk |
|---|---|---:|---|
| 1 | Establish memory benchmark | Measurement | Very low |
| 2 | Render-world-only meshes and buffers | ~81.5 MiB | Low |
| 3 | Preallocate voxel vectors | Several MiB | Very low |
| 4 | Compact billboard attributes | Significant GPU savings | Medium |
| 5 | Discard redundant source points | ~17.2+ MiB | Medium |
| 6 | Optimise XML discovery | Transient memory | Low |

I'd extend our existing LAB BENCH benchmarking infrastructure to record **working set, private memory and peak working set** at these checkpoints:

- Application initialisation.
- Catalogue loaded, single character visible.
- First LAB BENCH entry.
- Steady LAB BENCH playback.
- Return to single-character mode.
- After ten repeated grid toggles.

That would also help distinguish deliberate caching from an actual memory leak.

**My first implementation choice would be the render-world-only asset usage flags.** It's a small change with a substantial potential benefit, and we already have the rendering regression infrastructure to validate it.
