### Character details, performance figures, progress and notifications.

## Character and selection

character-loading = Loading character…
# $reason (String)
character-spawn-failed = Spawn failed: { $reason }
character-empty = No renderable voxels. Choose another model.
# Preserve the animation name exactly as it appears in the library.
# $clip (String)
clip-not-found = Clip “{ $clip }” is missing. Choose another clip.
error-check-log = Check the log for details.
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

## High graphics — Live visibility

# Points retained for drawing can still be hidden by another point.
# $retained (String)
# $submitted (String)
visibility-counts = { $retained } retained / { $submitted } submitted
visibility-points = Retained point colours
visibility-depth = Camera depth
visibility-pending = Sampling visibility…
visibility-bypassed = Visibility bypassed · Unfiltered indirect
# Fading characters use a separate surface pass outside the visibility count.
visibility-fade-excluded = Fading characters excluded
visibility-fade-only = Only fading characters visible
visibility-unavailable = Visibility unavailable · Fallback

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
# Popup headings. The reason and recovery advice appear below.
package-discovery-failed = Package discovery failed
package-switch-failed = Switch failed
# The key includes the origin, for example game/vanilla.
# $selector (String)
# $key (String)
package-ambiguous = Several packages match “{ $selector }”. Choose a full key such as { $key }.
# Multiple installed directories have the same full key.
# $key (String)
package-key-conflict = Multiple packages use { $key }. Check your asset roots.
# $package (String)
package-missing-library = { $package } has no local animations. Choose an animation library.
# Counts refer to skeleton particles and the number of positions in each animation frame.
# $model (String)
# $actual (Number)
# $required (Number)
package-particle-mismatch = { $model } has { $actual ->
    [one] { $actual } particle
   *[other] { $actual } particles
    }. This library requires { $required }. Choose a compatible library.
# $summary (String)
package-incompatible-models = { $summary }. Choose a compatible animation library.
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

## Renderer availability

renderer-fallback = Graphics fallback
# These titles appear above the fallback renderer used for this view.
renderer-ultra-pending = Waiting for Ultra
renderer-ultra-device = GPU limits prevent Ultra
renderer-ultra-budget = Ultra memory budget exceeded
renderer-ultra-view = Ultra unavailable for this view
renderer-ultra-pipeline = Ultra shader failed
renderer-ultra-incomplete = Ultra frame incomplete
renderer-vertex = Using vertex skinning and direct draws
renderer-compute = Using compute skinning and direct draws
renderer-indirect = Using Classic outlines with indirect draws
renderer-unavailable = Requested renderer unavailable

## Photograph results

# The notification shows the file path separately.
photo-saved = Screenshot saved
photo-failed = Photograph failed
photo-missing-camera = No viewer camera
photo-missing-viewport = No visible viewport
photo-character-not-ready = Character is not ready
photo-missing-model = No selected model
photo-missing-pixels = Missing screenshot pixels
