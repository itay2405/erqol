# mapx - minimap art from the game's own world map

Rebuilds `Game/erqol/erqol_map.pak` (read-only access to the game archives; needs Python 3.14+, `cryptography`, `Pillow`, `numpy`):

    python build_pack.py "<game>/erqol/erqol_map.pak"

- `archive.py` reads Data0..3/DLC `.bhd/.bdt` (public RSA keys in `keys.py`, from UXM-Selective-Unpack), DCX (Oodle via the game's `oo2core_6_win64.dll`, zstd), BXF4, TPF.
- `tiles.py` picks each tile's fully revealed variant using `menu/71_maptile.mtmskbnd` (XML: tile id `level*10000+x*100+y` -> mask).
- Calibration: tile (x, y) at L0 covers world x `7040 + 256x`, z `6016 + 256y` (same for the DLC and underground). Checked by `overlay.py`
  (grace positions from `regulation.bin` via `regulation.py`/`graces.py`, names via `fmgx.py`).

## Navigation pack

    python navgraph.py "<game>/erqol/erqol_nav.bin"

- `hktag.py` reads Havok 2018 tagfiles; `navgraph.py` takes the player-size navmeshes (`n*.hkx` in each `.nvmhktbnd.dcx`),
  merges faces into ~16 m nodes per tile, drops flat placeholder sheets, stitches open edges across tiles and places legacy
  dungeons with `WorldMapLegacyConvParam` (tile ground inside a legacy dungeon's footprint is stitched to it too). Then
  `portals.py` (run automatically) joins areas whose nodes nearly touch, and adds lifts and ladders: every asset flagged
  "move object" or "ladder" in `AssetEnvironmentGeometryParam`, plus the two Grand Lifts (by their graces), linking the
  heights walking can't connect. Format: `ERNV`, version 2, node/link counts, node positions, world ids, CSR links
  (bit 31: one-way), then the lift/ladder table (u32 count; u8 kind 1 lift / 2 ladder, u8 world, 2 pad, bottom xyz, top xyz).

## Boss resistances

`data/boss_npc.tsv` maps each boss (GameAreaParam row) to an NpcParam row, matched by name against Paramdex's
`ER/Names/NpcParam.txt` (spirit-summon rows skipped, "(Boss)" variants preferred, a few set by hand). The mod reads that
row's damage negation and status resistance live, so it follows game patches.
