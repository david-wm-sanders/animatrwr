# Plan 00029 — CLI review at Checkpoint A

[Back to the migration plan](../archive/plan_00029_clap_subcommands.md#stage-1--cli-contract-and-migration-inventory)

## Proposed help for 0.5.0

These sketches show what each page should teach. Clap will supply wrapping, standard switches and repeated option groups. Show the complete discovery options on every leaf. The viewer startup pose arrives in Stage 6, camera presets and `--size` in Stage 7.

### Root

```text
View, benchmark and export animated RWR characters

Usage: animatrwr [OPTIONS] [COMMAND]

Commands:
  view        Open the viewer (default)
  benchmark   Measure LAB BENCH playback and transitions [aliases: bench, lab]
  packages    List packages or check compatibility
  render      Export transparent PNGs with Photographrwr

Discovery:
      --rwr-dir <PATH>           Set the RWR installation
      --workshop-dir <PATH>      Replace automatic Workshop roots (repeatable)
      --asset-root <ALIAS=PATH>  Add a named package root (repeatable)

Options:
  -h, --help     Show help
  -V, --version  Show version

Without a command, viewer options work directly. Use view to name a model.
  animatrwr --window-size 1280x720
  animatrwr view --help
  animatrwr render --help
```

### View

```text
Usage: animatrwr view [OPTIONS] [MODEL]

  [MODEL]  Model stem or exact XML path relative to models/

Playback:
  -a, --animation <CLIP>  Clip name or numeric alias
  -t, --time <SECONDS>    Start at this playback time [default: 0]
      --paused            Hold the starting pose

Viewer:
      --window-size <WIDTHxHEIGHT>  Resizable window in pixels [default: fullscreen]
      --language <LOCALE>           Override system language [fallback: en-GB]
      --show-rot-cycle              Show the rotation button and enable F6

Character source and rotation:
  -p, --package <KEY>               Model package [default: game/vanilla]
      --animations-from <KEY>       Override the library (requires --package)
      --rotation <METHOD>           shortest-arc, local-transport or corrected-slerp
                                    [default: local-transport]
      --transport-range <LOW,HIGH>  Transition angles in degrees [default: 150,175]

  animatrwr view costume_panda -a running --paused -t 0.35
  animatrwr view -p game/vanilla.winter --animations-from game/vanilla
```

### Benchmark

```text
Usage: animatrwr benchmark [OPTIONS]
Aliases: bench, lab

Workload:
      --preset <PRESET>    quick or standard [default: quick]
      --grid <GRID>        full or partial [default: full]
      --skeleton <MODE>    off or overlay [default: off]
      --language <LOCALE>  Override the display language

Requires a looping running clip. The window is fixed at 800x600.
  animatrwr bench --preset standard --grid partial
  animatrwr lab --skeleton overlay
```

Repeat the character source and rotation group from `view` here and on render tasks.

### Packages check

```text
Usage: animatrwr packages check [OPTIONS] <KEY>

  <KEY>  Qualified package key or unique folder name

      --animations-from <KEY>  Override local animations or supply a missing library

  animatrwr packages check game/vanilla
  animatrwr packages check game/vanilla.winter --animations-from game/vanilla
```

### Render sequence

```text
Usage: animatrwr render sequence [OPTIONS] --output <DIR> <MODEL>

  <MODEL>  Model stem or exact XML path relative to models/

Frames:
  -o, --output <DIR>      Write 0001.png, 0002.png and so on
      --overwrite         Allow replacement of existing frames
  -a, --animation <CLIP>  Clip name or numeric alias [default: still]
      --fps <RATE>        Positive playback rate in frames/s [default: authored keys]
  -s, --size <WIDTHxHEIGHT>  Output pixels [default: 1024x1024]

Skeleton:
      --skeleton <MODE>  off, overlay or only [default: off]
      --joint-markers    Show joints with overlay or only

Camera:
      --camera <PRESET>  front, back, left, right, top or oblique [default: front]
      --yaw <DEG>        Override horizontal orbit
      --pitch <DEG>      Override vertical orbit
      --roll <DEG>       Clockwise roll [default: 0]
      --target <X,Y,Z>   Orbit centre in world units [default: automatic]
      --distance <N>     Fixed distance in world units, bypassing fit and padding
      --padding <PCT>    Automatic margin per side [default: 5]
      --fov <DEG>        Vertical field of view before zoom [default: 45]
      --zoom <FACTOR>    Optical magnification at fixed distance [default: 1]

  animatrwr render sequence costume_panda -a running --fps 30 -o frames
  animatrwr render sequence costume_panda --skeleton only --joint-markers -o rig
```

### Dispatch boundaries to test

- Keep viewer shorthand visible through the root example and `view --help`. Accept it only when no command was supplied. Reject viewer-only arguments on **either side** of another command. A root default must never count as an explicit viewer argument.
- Only discovery flags travel across levels. Preserve repeated roots, including an alias and a path containing spaces or another equals sign. Exercise a root before `render`, between `render` and `sequence`, and after the model.
- Bare `packages` and `render` should list their tasks and require a choice. Explicit `--help` succeeds. A typo such as `rendr` should suggest `render` without opening a window.
- Suggest replacements for retired switches when Clap identifies one as an unknown argument. Avoid scanning raw argument strings for old flags. A path or option value must never trigger a migration hint.
