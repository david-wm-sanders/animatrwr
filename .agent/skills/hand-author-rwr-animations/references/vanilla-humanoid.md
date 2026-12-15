# Vanilla humanoid rig

Measured on `game/vanilla` → `soldier_agent_female`. Use this map for the [Wave v02 example](wave-v02.md). Before reusing it on another model, compare the source skeleton's particle order, names, bind positions and directed sticks. Record any differences. A compatible frame count or particle count cannot establish anatomical correspondence.

## Model coordinates

- One model unit spans one voxel grid interval. In bind pose +Y points up, +Z forward and +X towards the character’s left. From the front, the character’s right appears on screen left. At yaw 90° the camera sits on +X and forward projects to screen left.
- The virtual hip pivot is the midpoint of particles 9 and 10, initially (0.5, 28.5, 0.5). Use this to reason about offsets, then write absolute XYZ coordinates. To mirror a bind-aligned pose, swap the left and right indices and reflect X about 0.5 with `x′ = 1 − x`. For a turned or translated character, reflect in the current body frame and transform back.
- The lowest bind voxel centres are at Y = 0. The resting foot particles sit at Y = 0.5. These are reference heights for this model. Photographrwr has no physical ground plane.
- All bind joints lie at Z = 0.5 with arms outstretched. The animated `still` action is a turned pose with raised hands. For an arms-down comparison use the first key of `salute`.

| Bind measure | Grid units |
| --- | ---: |
| Feet to head joint | 55 |
| Hip midpoint to shoulder midpoint / neck | 17 / 20 |
| Shoulder width / hip width | 14 / 10 |
| Upper arm / forearm | 8 / 7.0711 |
| Thigh / shin | 15 / 13 |

## Read the model

Find `<skeleton>` in the selected model XML. Number the particles from zero in source order. Each frame's nth `<position>` gives the absolute position of particle n. Only stick endpoints use the particle IDs. For example, the right elbow has XML ID 12274576 but occupies frame index 4, the fifth position. Keep the XML order even where adjacent positions alternate between the two sides.

The [data parser](../../../../crates/rwr_data/src/model.rs) resolves the IDs. Read the original XML for names. Each stick below is numbered in source order. The [asset conversion](../../../../crates/bevy_rwr_assets/src/model.rs) retains the first 17 sticks for rendering. Additional constraints on other rigs require separate review.

## Particles

| Index | ID | Name | XYZ | Mirror | Incident sticks |
|---:|---:|---|---|---:|---|
| 0 | 50 | head | (0.500, 55.500, 0.500) | 0 | [16] |
| 1 | 45 | neck | (0.500, 48.500, 0.500) | 1 | [14, 15, 16] |
| 2 | 15 | rightshoulder | (-6.500, 45.500, 0.500) | 3 | [6, 7, 12, 14] |
| 3 | 25 | leftshoulder | (7.500, 45.500, 0.500) | 2 | [7, 9, 10, 15] |
| 4 | 12274576 | rightelbow | (-14.500, 45.500, 0.500) | 5 | [12, 13] |
| 5 | 12273840 | leftelbow | (15.500, 45.500, 0.500) | 4 | [10, 11] |
| 6 | 12274112 | righthand | (-21.500, 44.500, 0.500) | 7 | [13] |
| 7 | 12273488 | lefthand | (22.500, 44.500, 0.500) | 6 | [11] |
| 8 | 1 | midspine | (0.500, 35.500, 0.500) | 8 | [5, 6, 8, 9] |
| 9 | 10 | righthip | (-4.500, 28.500, 0.500) | 10 | [1, 2, 5] |
| 10 | 20 | lefthip | (5.500, 28.500, 0.500) | 9 | [2, 3, 8] |
| 11 | 12285328 | rightknee | (-4.500, 13.500, 0.500) | 12 | [0, 1] |
| 12 | 21 | leftknee | (5.500, 13.500, 0.500) | 11 | [3, 4] |
| 13 | 12285680 | rightfoot | (-4.500, 0.500, 0.500) | 14 | [0] |
| 14 | 22 | leftfoot | (5.500, 0.500, 0.500) | 13 | [4] |

## Directed sticks

Mirror gives the corresponding stick index. “Reversed” means its endpoints run in the opposite order after swapping sides. The reference is a stick index. Its projection supplies the secondary axis for roll.

| Index | From → to | Length | Mirror | Reference | Unit direction | Secondary axis |
|---:|---|---:|---:|---:|---|---|
| 0 | 13 rightfoot → 11 rightknee | 13.0000 | 4 reversed | 2 | (0.000, 1.000, 0.000) | (1.000, 0.000, 0.000) |
| 1 | 11 rightknee → 9 righthip | 15.0000 | 3 reversed | 2 | (0.000, 1.000, 0.000) | (1.000, 0.000, 0.000) |
| 2 | 9 righthip → 10 lefthip | 10.0000 | 2 reversed | 1 | (1.000, 0.000, 0.000) | (0.000, 1.000, 0.000) |
| 3 | 10 lefthip → 12 leftknee | 15.0000 | 1 reversed | 2 | (0.000, -1.000, 0.000) | (1.000, 0.000, 0.000) |
| 4 | 12 leftknee → 14 leftfoot | 13.0000 | 0 reversed | 2 | (0.000, -1.000, 0.000) | (1.000, 0.000, 0.000) |
| 5 | 9 righthip → 8 midspine | 8.6023 | 8 | 8 | (0.581, 0.814, 0.000) | (-0.814, 0.581, 0.000) |
| 6 | 8 midspine → 2 rightshoulder | 12.2066 | 9 | 14 | (-0.573, 0.819, 0.000) | (0.819, 0.573, 0.000) |
| 7 | 2 rightshoulder → 3 leftshoulder | 14.0000 | 7 reversed | 6 | (1.000, 0.000, 0.000) | (0.000, 1.000, 0.000) |
| 8 | 10 lefthip → 8 midspine | 8.6023 | 5 | 5 | (-0.581, 0.814, 0.000) | (0.814, 0.581, 0.000) |
| 9 | 8 midspine → 3 leftshoulder | 12.2066 | 6 | 15 | (0.573, 0.819, 0.000) | (0.819, -0.573, 0.000) |
| 10 | 3 leftshoulder → 5 leftelbow | 8.0000 | 12 | 9 | (1.000, 0.000, 0.000) | (0.000, 1.000, 0.000) |
| 11 | 5 leftelbow → 7 lefthand | 7.0711 | 13 | 9 | (0.990, -0.141, 0.000) | (0.141, 0.990, 0.000) |
| 12 | 2 rightshoulder → 4 rightelbow | 8.0000 | 10 | 6 | (-1.000, 0.000, 0.000) | (0.000, 1.000, 0.000) |
| 13 | 4 rightelbow → 6 righthand | 7.0711 | 11 | 6 | (-0.990, -0.141, 0.000) | (-0.141, 0.990, 0.000) |
| 14 | 2 rightshoulder → 1 neck | 7.6158 | 15 reversed | 6 | (0.919, 0.394, 0.000) | (-0.394, 0.919, 0.000) |
| 15 | 1 neck → 3 leftshoulder | 7.6158 | 14 reversed | 9 | (0.919, -0.394, 0.000) | (0.394, 0.919, 0.000) |
| 16 | 1 neck → 0 head | 7.0000 | 16 | 14 | (0.000, 1.000, 0.000) | (1.000, 0.000, 0.000) |

## Joint graph

Node labels give the frame index and joint. Edge labels give the stick index. This diagram uses undirected edges to keep the head above the feet. Use the table for the actual direction of each stick.

```mermaid
flowchart TD
    h["0 head"] ---|16| n["1 neck"]
    n ---|14| rs["2 right shoulder"]
    n ---|15| ls["3 left shoulder"]
    rs ---|7| ls
    rs ---|12| re["4 right elbow"]
    re ---|13| rh["6 right hand"]
    ls ---|10| le["5 left elbow"]
    le ---|11| lh["7 left hand"]
    rs ---|6| m["8 midspine"]
    ls ---|9| m
    m ---|5| rp["9 right hip"]
    m ---|8| lp["10 left hip"]
    rp ---|2| lp
    rp ---|1| rk["11 right knee"]
    rk ---|0| rf["13 right foot"]
    lp ---|3| lk["12 left knee"]
    lk ---|4| lf["14 left foot"]
```

The torso has three closed triangles. The hips share the midspine, and the shoulders share both the midspine and neck. When you move a shoulder, inspect all four incident sticks. Assign each joint once per frame. The hip midpoint is a convenient pivot with no separate particle.

## Work through one arm

For a relaxed hello, start with the right shoulder slightly below bind height. Move the elbow out towards negative X and forward along positive Z. Bend the forearm up and leave clear space between the hand and the face. Compare the two static attempts that led to the key at 0.6 seconds.

| Particle | First attempt XYZ | Revised XYZ |
| --- | --- | --- |
| 2 · right shoulder | (−6.5, 45.35, 0.5) | (−6.5, 45.35, 0.5) |
| 4 · right elbow | (−13.5, 44.35, 4.242) | (−12.5, 48.35, 4.859) |
| 6 · right hand | (−14.5, 51.35, 4.242) | (−14, 54.792, 7.359) |

The first elbow looked square and the hand nearly touched the face in profile. Lifting the elbow four units and bringing the hand 2.5 units ahead of it opened up the silhouette. In the revision the upper arm length is 8.00006 and the forearm length is 7.07102. The hands end in single particles, so use arm direction and silhouette to suggest the gesture.

## Check roll

A stick fixes its direction but leaves rotation around that direction open. The [rest frame calculation](../../../../crates/bevy_rwr_assets/src/skeleton.rs) selects a nearby reference stick and projects it perpendicular to the primary direction. The same index supplies the animated reference during [playback](../../../../crates/bevy_voxel_anim/src/animation.rs). For a degenerate projection the renderer falls back to transporting the rest axis.

The right forearm (13) uses the midspine-to-right-shoulder stick (6). Changing the shoulder can twist the forearm even if both its endpoints stay put. Inspect a skinned oblique view when the stick pose looks right but the limb appears twisted. Preserve the directed endpoints, especially on the legs where the two sides run in opposite directions.

## Diagnose shortening

Measure the distance between the stick's two positions. For each authored key and at intermediate playback times, compare `100 × (length / bind_length − 1)` with zero. Negative values mean shortening. Straight interpolation between positions on an arc cuts across the arc, so two perfectly measured keys can still produce a short limb in between.

| Clip | Largest observed shortening at 30 Hz | Where to inspect |
| --- | ---: | --- |
| Vanilla `salute` | 84.46% | Right forearm at 3.5 s, length 1.10 between two keys measuring 7.07 |
| Hand-authored wave v01 | 3.65% | Right forearm at 0.767 s, first return sweep |
| Hand-authored wave v02 | 2.69% | Right forearm at 1.167 s, second return sweep |

These are sampled observations on this rig. Use them to locate problems. Judge acceptable variation for the specific action. Skinning rotates and translates a rigid voxel segment around its first endpoint, so a shortened stick can leave the visible hand beyond its marker. Compare the side view with the measured 3D length to separate foreshortening from collapse. If the length really drops, hand-write a passing key along the intended arc and recheck both neighbouring intervals.
