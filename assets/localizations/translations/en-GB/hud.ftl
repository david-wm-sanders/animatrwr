### Character details, performance figures, progress and notifications.

## Character and selection

character-loading = Loading character…
# $reason (String)
character-spawn-failed = Spawn failed: { $reason }
# The built-in character appears when no installed catalogue is available.
character-embedded = Embedded character
package-label = Package:
animation-library-label = Animations:
model-label = Model:
clip-label = Clip:
# The viewer supplies the position and total together, for example 5/12.
# $position (String)
# $name (String)
selection-indexed-name = [{ $position }] { $name }

## Performance — Bottom left

# Both values are formatted numbers. Frame time is in milliseconds.
# $fps (String)
# $ms (String)
performance-frame-stats = FPS: { $fps } ({ $ms } ms)
# The viewer has already formatted the voxel total with digit separators.
# $count (String)
voxel-count = Voxels: { $count } gpu

## Package switching

package-waiting-for-catalogue = Waiting for startup catalogue
# $package (String)
package-scanning = Scanning { $package }
# $package (String)
package-loading = Loading { $package }
# $package (String)
# $ready (Number)
# $total (Number)
package-loading-progress = Loading { $package }   |   { $ready }/{ $total } files
# $shortcut (String)
package-cancel-hint = { $shortcut } to cancel
# $reason (String)
package-discovery-failed = Package discovery failed: { $reason }
# $reason (String)
package-switch-failed = Switch failed: { $reason }
# Use the total for the plural. The three counts that follow are already formatted.
# $total (Number)
# $incompatible (String)
# $failed (String)
# $wrong (String)
package-skipped-models = { $total ->
    [one] Skipped { $total } model
   *[other] Skipped { $total } models
    } · { $incompatible } incompatible, { $failed } invalid or empty, { $wrong } wrong type

## LAB BENCH — Model total

# Counts every spawned character in the grid, including off-screen characters.
# $count (Number)
grid-model-count = { $count ->
    [one] LAB BENCH ({ $count } model)
   *[other] LAB BENCH ({ $count } models)
    }

## Benchmark — Presets

# $preset (String)
benchmark-title = Benchmark: { $preset }
benchmark-preset-quick = Quick
benchmark-preset-standard = Standard

## Benchmark — Phases

benchmark-phase-catalogue = Loading catalogue...
benchmark-phase-single-warmup = Single warmup
benchmark-phase-playing-warmup = Playing warmup
benchmark-phase-playing = Playing
benchmark-phase-paused-warmup = Paused warmup
benchmark-phase-paused = Paused
benchmark-phase-grid-transitions = Grid transitions

## Photograph results

# The notification shows the file path separately.
photo-saved = Screenshot saved
photo-failed = Photograph failed
photo-missing-camera = No viewer camera
photo-missing-viewport = No visible viewport
photo-character-not-ready = Character is not ready
photo-missing-model = No selected model
photo-missing-pixels = Missing screenshot pixels
