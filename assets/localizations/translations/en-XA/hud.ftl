### Character details, performance figures, progress and notifications.

## Character and selection

character-loading = [Ļöåðïñĝ ţĥé çĥåŕåçţéŕ…]
character-spawn-failed = [Spåwn· fåïléd··: { $reason }]
character-empty = [Ñö réñðéråblé··· vöxëlš··. Çhöösé·· åñöţhér·· möðél·.]
# Preserve the animation name exactly as it appears in the library.
clip-not-found = [Çlïp· “{ $clip }” ïš mïššïñĝ··. Çhöösé·· åñöţhér·· çlïp·.]
error-check-log = [Çhéçķ·· ţhé lög· för ðéţåïlš··.]
# The built-in character appears when no installed catalogue is available.
character-embedded = [· Embedded character ··]
package-label = [Päçkåġë··]:
animation-library-label = [Äñïmåţïönš···]:
model-label = [Möðël··]:
clip-label = [Çlïp··]:
# The viewer supplies the position and total together, for example 5/12.
selection-indexed-name = [{ $position }] { $name }

## Performance — Bottom left

# Both values are formatted numbers. Frame time is in milliseconds.
performance-frame-stats = [FPS: { $fps } ({ $ms } ms) ··]
# The viewer has already formatted the voxel total with digit separators.
voxel-count = [Vöxëls: { $count } gpu ··]

## High graphics — Live visibility

# Points retained for drawing can still be hidden by another point.
visibility-counts = [{ $retained } rétåïnéd·· / { $submitted } sübmïttéd··]
visibility-points = [Rétåïnéd·· pöïnt· çölöürs··]
visibility-depth = [Çåmérå·· dépţh·]
visibility-pending = [Såmplïng·· vïsïbïlïtý···…]
visibility-bypassed = [Vïsïbïlïtý·· býpåsséd·· · Ünfïltéréd··· ïndïréçt··]
# Fading characters use a separate surface pass outside the visibility count.
visibility-fade-excluded = [Fådïng·· çhåråçtérs··· éxçlüdéd··]
visibility-fade-only = [Önlý· fådïng·· çhåråçtérs··· vïsïblé··]
visibility-unavailable = [Vïsïbïlïtý·· ünåvåïlåblé··· · Fållbåçk··]

## Package switching

package-waiting-for-catalogue = [Wåïtïng·· för· stårtûp·· cåtålögûé···]
package-scanning = [Scånnïng·· { $package }]
package-loading = [Löådïng·· { $package }]
package-loading-progress = [Löådïng·· { $package }   |   { $ready }/{ $total } fïlés·]
package-cancel-hint = [{ $shortcut } tö cåncél··]
# Popup headings. The reason and recovery advice appear below.
package-discovery-failed = [Påçķåĝé ðïšçövéŕý fåïļéð]
package-switch-failed = [Swïtch·· fåïléd··]
# The key includes the origin, for example game/vanilla.
package-ambiguous = [Šévéŕål·· påçķåĝéš··· måţçh·· “{ $selector }”. Çhöösé·· å füll· ķéý· šüçh åš { $key }.]
# Multiple installed directories have the same full key.
package-key-conflict = [Mülţïplé··· påçķåĝéš··· üšé { $key }. Çhéçķ·· ýöür åššéţ· rööţš··.]
package-missing-library = [{ $package } håš ñö löçål·· åñïmåţïöñš···. Çhöösé·· åñ åñïmåţïöñ··· lïbråŕý··.]
# Counts refer to skeleton particles and the number of positions in each animation frame.
package-particle-mismatch = [{ $model } håš { $actual ->
    [one] { $actual } påŕţïçlé··
   *[other] { $actual } påŕţïçléš···
    }. Ţhïš· lïbråŕý·· réqüïréš·· { $required }. Çhöösé·· å çömpåţïblé··· lïbråŕý··.]
package-incompatible-models = [{ $summary }. Çhöösé·· å çömpåţïblé··· åñïmåţïöñ··· lïbråŕý··.]
# Use the total for the plural. The three counts that follow are already formatted.
package-skipped-models = { $total ->
    [one] Škïppëd·· { $total } model
   *[other] Škïppëd·· { $total } models
    } · { $incompatible } incompatible, { $failed } invalid or empty, { $wrong } wröng· týpë··

## LAB BENCH — Model total

# Counts every spawned character in the grid, including off-screen characters.
grid-model-count = { $count ->
    [one] [LÅB· BÉNCH· ({ $count } mödél·)]
   *[other] [LÅB· BÉNCH· ({ $count } mödéls··)]
    }

## Benchmark — Presets

benchmark-title = [Bénchmårk···: { $preset }]
benchmark-preset-quick = [Qûïçk·]
benchmark-preset-standard = [Ståndård··]

## Benchmark — Phases

benchmark-phase-catalogue = [Löådïng·· cåtålögûé···...]
benchmark-phase-single-warmup = [Sïnglé·· wårmûp··]
benchmark-phase-playing-warmup = [Plåyïng·· wårmûp··]
benchmark-phase-playing = [Plåyïng··]
benchmark-phase-paused-warmup = [Påûséd·· wårmûp··]
benchmark-phase-paused = [Påûséd··]
benchmark-phase-grid-transitions = [Grïd· trånsïtïöns···]

## Renderer availability

renderer-fallback = [Gråphïçs·· fållbåçk··]
renderer-ultra-pending = [Wåïtïng·· för· Ûltrå··]
renderer-ultra-device = [GPÛ· lïmïts·· prévënt·· Ûltrå··]
renderer-ultra-budget = [Ûltrå·· mémöry·· bûdgét·· éxçéédéd···]
renderer-ultra-view = [Ûltrå·· ûnåvåïlåblé··· för· thïs· vïéw·]
renderer-ultra-pipeline = [Ûltrå·· shådér·· fåïléd··]
renderer-ultra-incomplete = [Ûltrå·· fråmé·· ïnçömplété···]
renderer-vertex = [Ûsïng· vértéx·· skïnnïng·· ånd· dïréçt·· dråws·]
renderer-compute = [Ûsïng· çömpûté·· skïnnïng·· ånd· dïréçt·· dråws·]
renderer-indirect = [Ûsïng·· Çlåssïç·· öûtlïnës·· wïth· ïndïréçt·· dråws·]
renderer-unavailable = [Réqûéstéd·· réndérér·· ûnåvåïlåblé···]

## Photograph results

# The notification shows the file path separately.
photo-saved = [Scréénshöt·· såvéd·]
photo-failed = [Phötögråph··· fåïléd··]
photo-missing-camera = [Nö· vïéwér·· çåmérå··]
photo-missing-viewport = [Nö· vïsïblé·· vïéwpört··]
photo-character-not-ready = [Çhåråçtér··· ïs· nöt· réådy·]
photo-missing-model = [Nö· séléçtéd·· mödél·]
photo-missing-pixels = [Mïssïng·· sçréénshöt··· pïxéls··]
