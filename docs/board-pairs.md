# Arcade first-pair ledger

> Historical arcade work. For current scope and coverage see [Neo Geo MVS](mvs.md#cartridge-coverage).

**Source review, not support.** The inventory matched 585 game set names plus one BIOS (not a game). Its 231 keys comprise 81 multi-set buckets (435 sets) and 150 singletons. These are hardware-flag or driver-file heuristics, not 231 boards. The tables preserve the original proposals even where the review rejects them. Other unselected parents in multi-set buckets remain depth candidates, not automatic members of the chosen profile.

**Decision:** 4 mandatory pairs, 44 further source-backed family proposals, 19 provisional comparisons, 6 parent gaps and 8 split holds. Plus 150 singleton holds. Only the first two categories are recommended starting points. No count here measures boot, recording, acceptance or parity.

**Trace:** Team FB Neo and contributors, [libretro/FBNeo `88e7f4a5966d1f5f6e9a6ea889c406dce7b3d4ab`](https://github.com/libretro/FBNeo/tree/88e7f4a5966d1f5f6e9a6ea889c406dce7b3d4ab/src/burn/drv) (FBNeo license and file-specific notices). Read the `BurnDriver` layout in `src/burn/burnint.h`; look up each short name in the cited driver under `src/burn/drv` (append `.cpp`). Compare parent field and `BDF_CLONE`, hardware and system labels, then follow init, frame, draw and scan callbacks. DAT matches alone do not establish any of these. Addresses below are hexadecimal.

## How to read the decisions

- **M — mandatory:** retain the original reference pairs for MVS (#25), CPS-1 (#1), CPS-2 (#3) and CPS-3 (#4). These priorities belonged to the former arcade plan.
- **F — family:** source confirms a shared implementation path for these parents, not identical physical PCBs or every variant in the bucket.
- **P — provisional:** two parents worth comparing, but the indicated boundary or title independence needs review before counting a pair.
- **C — clone gap / S — split:** no qualifying pair proposed. Keep the two original probes visible for investigation only. Parent names in the clone register are not substitutes.

Within a cell, names are in first → second order. A single callback applies to both; a slash separates alternatives in set order. “Keep” retains both original probes in order. A new pair replaces the original proposal, not the inventory. The trace follows the **reviewed** pair, or the original probes on holds. Same-named static functions in different files are not shared code. For file keys the key itself cites the source.

### Hardware flags

| # | Inventory key | Original probes | Review | Source: init → frame | Why / what to check |
| ---: | --- | --- | --- | --- | --- |
| 1 | `CAPCOM_CPS1` | `ffight` → `sf2` | **M** keep | `capcom/d_cps1` · `DrvInit` → `Cps1Frame` | Final Fight / Street Fighter II. Standard CPS-1 sound; compare button layouts and register tables. |
| 2 | `CAPCOM_CPS1_QSOUND` | `dino` → `punisher` | **F** keep | `capcom/d_cps1` · `TwelveMhzInit` → `Cps1Frame` | CPS-1 sound variant, not a new CPU family. Both take the 12 MHz wrapper and QSound path. |
| 3 | `CAPCOM_CPS2` | `avsp` → `sfa3` | **M** keep | `capcom/d_cps2` · `Cps2Init` → `Cps2Frame` | Alien vs. Predator / Street Fighter Alpha 3. Follow `Cps2Frame` into `CpsRunRasterFrame`, not the plain CPS-1 schedule. |
| 4 | `CAPCOM_CPS3` | `redearth` → `sfiii3` | **M** keep | `cps3/d_cps3` · `redearthInit` / `sfiii3Init` → `cps3Frame` | Red Earth / Street Fighter III: Third Strike. Distinct setup, shared SH-2, DMA and IRQ schedule. |
| 5 | `CAVE_68K_ONLY` | `ddonpach` → `guwange` | **P** keep | `cave/d_dodonpachi` / `cave/d_guwange` · `DrvInit` → `DrvFrame` | Separate drivers, different vblank and sprite modes. Keep provisional; see [Cave timing](#cave-timing). |
| 6 | `CAVE_68K_Z80` | `agallet` → `metmqstr` | **F** `agallet` → `sailormn` | `cave/d_sailormn` · `agalletInit` / `sailormnInit` → `DrvFrame` | Both call `gameInit` with Z80, YM2151 and two MSM6295s. `metmqstr` has its own driver; CPU mix alone is insufficient. |
| 7 | `CAVE_CV1000` | `akatana` → `ddpdfk` | **F** keep | `cave/d_cv1k` · `DrvInit` → `DrvFrame` | SH-3 and YMZ770 in common setup. Keep CA021 and CA019 identifiers distinct; check memory sizing. |
| 8 | `IGS_PGM` | `espgal` → `ket` | **F** keep | `pgm/d_pgm` · `espgalInit` / `ketsuiInit` → `pgmFrame` | Both PGM-based wrappers call `pgmInit`. Compare per-set setup before reusing the PGM frame and scan paths; check firmware independently. |
| 9 | `IREM_M62` | `horizon` → `kungfum` | **P** keep | `irem/d_m62` · `HorizonInit` / `KungfumInit` → `M62Frame` | Different `HorizonMachineInit` / `KungfumMachineInit` and draw paths. Compare Z80 banking and scroll layout. |
| 10 | `IREM_M72` | `hharry` → `rtype` | **F** `nspirit` → `loht` | `irem/d_m72` · `nspiritInit` / `lohtInit` → `DrvFrame` | Both use `common_080000_0a0000`, `sound_ram_map` and `Z80_FAKE_NMI`. `rtype` uses a different map; `hharry` uses sound ROM and real NMI. See variant notes. |
| 11 | `IREM_M92` | `hook` → `inthunt` | **F** keep | `irem/d_m92` · `hookInit` / `inthuntInit` → `DrvFrame` | Both enter `DrvInit` with the same mode but different first graphics lengths. Check sprite buffering. |
| 12 | `KANEKO16` | `gtmr2` → `mgcrystl` | **S** hold | `pst90s/d_kaneko16` · `Gtmr2Init` / `MgcrystlInit` → `GtmrFrame` / `ExplbrkrFrame` | `GtmrFrame` / `GtmrScan` vs `ExplbrkrFrame` / `ExplbrkrScan`; separate audio and render profiles. One probe each. |
| 13 | `KANEKO_SKNS` | `cyvern` → `puzzloop` | **F** keep | `pst90s/d_suprnova` · `CyvernInit` / `PuzzloopInit` → `DrvFrame` | Super Nova: shared SH-2 and YMZ280B path. Check per-set graphics and input setup. |
| 14 | `MIDWAY_TUNIT` | `mk` → `nbajamte` | **F** keep | `midway/d_tunit` · `MkInit` / `NbajamteInit` → `TUnitFrame` | Both reach `TUnitInit`. `mk` here is the T-Unit parent; do not infer that from the game title alone. |
| 15 | `SEGA_HANGON` | `enduror` → `sharrier` | **P** `hangon` → `sharrier` | `sega/d_hangon` · `HangonInit` / `SharrierInit` → `HangonYM2203Frame` | Both call `System16Init` and run the YM2203 frame, but `hangon` uses `HangonAltRender`. `enduror` uses `HangonFrame`. |
| 16 | `SEGA_OUTRUN` | `outrun` → `shangon` | **P** keep | `sega/d_outrun` · `OutrunInit` / `ShangonInit` → `OutrunFrame` | `OutrunRender` vs `ShangonRender`; compare road, steering and cabinet inputs before pooling. |
| 17 | `SEGA_SYSTEM1` | `choplift` → `nob` | **F** `flicky` → `upndown` | `sega/d_sys1` · `FlickyInit` / `UpndownInit` → `System1Frame` | Both enter `System1Init` with the same tile and sprite region counts and sizes. `wbml` is System 2 with `System2Render` despite the flag. |
| 18 | `SEGA_SYSTEM16A` | `fantzone` → `shinobi` | **F** keep | `sega/d_sys16a` · `FantzoneInit` / `ShinobiInit` → `System16AFrame` | A-specific render and frame in `sega/sys16_run.cpp`; keep apart from B. |
| 19 | `SEGA_SYSTEM16B` | `altbeast` → `goldnaxe` | **F** keep | `sega/d_sys16b` · `AltbeastInit` / `GoldnaxeInit` → `System16BFrame` | B-specific render and frame. Compare auxiliary CPU scheduling, not just common scan code. |
| 20 | `SEGA_SYSTEM18` | `astorm` → `shdancer` | **F** keep | `sega/d_sys18` · `System16Init` → `System18Frame` | Both use `System16Init` but run System 18 frame and renderer. Do not fold into System 16. |
| 21 | `SEGA_SYSTEM32` | `ga2` → `spidman` | **F** keep | `sega/d_segas32` · `Ga2Init` / `SpidmanInit` → `DrvFrame` | Both install `system32_v60_map` and `system32_sound_init`. Check I/O callbacks separately. |
| 22 | `SEGA_SYSTEMX` | `aburner2` → `thndrbld` | **F** keep | `sega/d_xbrd` · `Aburner2Init` / `ThndrbldInit` → `XBoardFrame` | X-board frame, renderer and scan. Check analog ranges and axis polarity per cabinet. |
| 23 | `SETA2` | `grdians` → `penbros` | **F** keep | `pst90s/d_seta2` · `grdiansInit` / `penbrosInit` → `grdiansFrame` | 68000 and X1-010; compare bank and peripheral addresses in each init. |
| 24 | `SETA_SSV` | `dynagear` → `stmblade` | **P** keep | `pst90s/d_ssv` · `DynagearInit` / `StmbladeInit` → `DrvFrame` | `DrvCommonInit` selects `SurvartsV60Map` vs `StmbladeV60Map` and different ES5506 banks. |
| 25 | `SNK_NEOGEO` | `mslug` → `pbobblen` | **M** keep | `neogeo/d_neogeo` · `NeoInit` → `NeoFrame` | Metal Slug / Puzzle Bobble. Same MVS callbacks; only `mslug` sets `HARDWARE_SNK_SWAPP`. Widths 304 vs 320. |
| 26 | `TAITO_TAITOB` | `hitice` → `rambo3` | **F** `rambo3` → `spacedx` | `taito/d_taitob` · `Rambo3Init` / `PbobbleInit` → `DrvFrame` | `CommonInit` selects YM2610 and the same sprite buffering. Keep `hitice` as a separate sound and framebuffer variant. See [Taito profiles](#taito-profiles). |
| 27 | `TAITO_TAITOF2` | `deadconx` → `dondokod` | **F** `growl` → `ninjak` | `taito/d_taitof2` · `GrowlInit` / `NinjakInit` → `TaitoF2Frame` | Both call `TaitoF2Init` and use `TaitoF2PriDraw`; prior choices use `FootchmpDraw` and `TaitoF2PriRozDraw`. |
| 28 | `TAITO_TAITOX` | `superman` → `twinhawk` | **S** hold | `taito/d_taitox` · `SupermanInit` / `TwinhawkInit` → `TaitoXFrame` | Distinct processors, clocks, IRQ levels and sound paths. No second parent per profile. See [Taito profiles](#taito-profiles). |
| 29 | `TAITO_TAITOZ` | `aquajack` → `chasehq` | **F** keep | `taito/d_taitoz` · `AquajackInit` / `ChasehqInit` → `TaitoZFrame` | Both initialize TC0150ROD and TC0100SCN. Different priority setup and draw callbacks; check cabinet controls. |

### Driver keys: Atari through Midway

| # | Inventory key | Original probes | Review | Source: init → frame | Why / what to check |
| ---: | --- | --- | --- | --- | --- |
| 30 | `atari/d_gauntlet` | `gaunt22p` → `gauntlet2p` | **C** hold | `Gaunt2Init` / `Gaunt2pInit` → `DrvFrame` | Two separate two-player clones, neither parent present. Keep two cabinet probes, not two parent sets. |
| 31 | `dataeast/d_cninja` | `edrandy` → `robocop2` | **S** hold | `EdrandyInit` / `Robocop2Init` → `EdrandyFrame` / `Robocop2Frame` | Work RAM at `194000` vs `1b8000`, distinct frame and draw routines. Hold as two profiles. |
| 32 | `dataeast/d_dec0` | `baddudes` → `robocop` | **F** `baddudes` → `hbarrel` | `BaddudesInit` / `HbarrelInit` → `DrvFrame` | Both call `Dec0MachineInit` and share `BaddudesScan`. `robocop` has separate scheduling; `slyspy` uses `Dec1Frame`. |
| 33 | `dataeast/d_deco32` | `captaven` → `nslashers` | **C** hold | `CaptavenInit` / `NslasherInit` → `DrvFrame` / `DrvZ80Frame` | Only `captaven` is a parent. The clone runs `DrvZ80Frame`, not `DrvFrame`; resolve sound profile even if the parent becomes available. |
| 34 | `dataeast/d_rohga` | `nitrobal` → `rohga` | **P** keep | `NitrobalInit` / `RohgaInit` → `DrvFrame` | Different `deco16Init` options, sprite RAM at `340000` vs `3d0000`, separate draw routines. |
| 35 | `galaxian/d_galaxian` | `frogger` → `galaxian` | **F** `armorcar` → `scobra` | `ArmorcarInit` / `ScobraInit` → `GalFrame` | `ArmorcarInit` calls `ScobraInit` → `MapScobra` and Konami AY sound. Do not equate Frogger and base Galaxian via `GalFrame`. |
| 36 | `konami/d_dbz` | `dbz` → `dbz2` | **F** keep | `dbzInit` / `dbz2Init` → `DrvFrame` | Shared dual K053936 setup plus K056832 and K053247. Check layer priorities. |
| 37 | `konami/d_gberet` | `mrgoemon` → `rushatck` | **C** hold | `MrgoemonInit` / `GberetInit` → `DrvFrame` | `rushatck` is not the parent. GX621 vs GX577: review banking before choosing a replacement. |
| 38 | `konami/d_moo` | `bucky` → `moomesa` | **P** keep | `BuckyInit` / `MooInit` → `DrvFrame` | GX173 vs GX151. Both set up K056832, K053247 and K054539; sample address spans differ. |
| 39 | `konami/d_mystwarr` | `metamrph` → `mystwarr` | **F** `metamrph` → `viostorm` | `MetamrphInit` / `ViostormInit` → `DrvFrame` | Both GX224, with K055555, K054338 and work RAM at `200000`; `mystwarr` is GX128. |
| 40 | `konami/d_nemesis` | `nemesis` → `salamand` | **S** hold | `NemesisInit` / `SalamandInit` → `NemesisFrame` / `SalamandFrame` | GX400 `NemesisSoundInit` (K005289, AY) vs GX587 `SalamandSoundInit` (K007232); distinct frame paths. |
| 41 | `konami/d_tmnt` | `ssridersubc` → `tmnt2pj` | **C** hold | `SsridersInit` / `TmntInit` → `SsridersFrame` / `TmntFrame` | Only `blswhstl` is a parent (GX060). Four clones span other GX IDs and frame routines; see clone register. |
| 42 | `midway/d_yunit` | `narc` → `smashtv` | **P** `smashtv` → `totcarn` | `SmashtvInit` / `TotcarnInit` → `DrvFrame` | Keep Y Unit versus Y Unit, both six-bit graphics but different clocks and sound systems. `narc` is Z Unit, eight-bit. |

### Driver keys: pre90s

| # | Inventory key | Original probes | Review | Source: init → frame | Why / what to check |
| ---: | --- | --- | --- | --- | --- |
| 43 | `pre90s/d_1943` | `1943` → `1943kai` | **P** keep | `DrvInit` → `DrvFrame` | Dual Z80 and two YM2203s. Kai is a separate FBNeo parent but an updated game; require independent-title review. |
| 44 | `pre90s/d_asteroids` | `astdelux` → `llander` | **P** `asteroid` → `astdelux` | `AsteroidInit` / `AstdeluxInit` → `DrvFrame` | Compare the two Asteroids vector paths first; Deluxe adds POKEY. Keep Lunar Lander controls separate. |
| 45 | `pre90s/d_btime` | `bnj` → `btime` | **C** hold | `BnjInit` / `BtimeInit` → `BtimeFrame` | Only `btime` is a parent. Different draw callbacks despite shared frame. |
| 46 | `pre90s/d_cclimber` | `cclimber` → `ckong` | **F** keep | `cclimberInit` / `ckongInit` → `DrvFrame` | Both use `DrvInit`; compare setup flags and graphics layout. Do not use two Crazy Kong revisions as the first test. |
| 47 | `pre90s/d_ddragon` | `ddragon` → `ddragon2` | **S** hold | `DdragonInit` / `Ddragon2Init` → `DrvFrame` | Original uses M6809 sound and MSM5205s; sequel initializes two Z80s and moves palette RAM from `1000` to `3c00`. |
| 48 | `pre90s/d_dkong` | `dkong` → `dkongjr` | **F** keep | `dkongInit` / `dkongjrInit` → `DrvFrame` | Both call `DrvInit` in mode 0 and use `dkongDraw`. `dkong3` has separate frame and scan. |
| 49 | `pre90s/d_galaga` | `digdug` → `galaga` | **P** keep | `digdugInit` / `galagaInit` → `DrvFrame` | `namcoInitBoard` selects distinct machine configs, map tables and scans. Dig Dug also initializes EAROM. |
| 50 | `pre90s/d_lwings` | `avengers` → `trojan` | **F** keep | `AvengersInit` / `TrojanInit` → `DrvFrame` | `AvengersInit` delegates to `TrojanInit` (three Z80s and MSM5205). Check wrapper-specific state. |
| 51 | `pre90s/d_mappy` | `digdug2` → `superpac` | **F** `digdug2` → `todruaga` | `Digdug2Init` → `DrvFrame` | Same `Digdug2Init` and `MappyDraw`; `superpac` has its own init and renderer. |
| 52 | `pre90s/d_mcr` | `kick` → `tapper` | **F** `shollow` → `tron` | `ShollowInit` / `TronInit` → `DrvFrame` | Both call `DrvInit(90010)`; `kick` selects 90009 and `tapper` 91490. |
| 53 | `pre90s/d_mcr3` | `rampage` → `spyhunt` | **S** hold | `RampageInit` / `SpyhuntInit` → `DrvFrame` / `CSDSSIOFrame` | `DrvInit(0)` vs `SpyhuntCommonInit(2)` with `CSDSSIOFrame`; separate sound and video paths. |
| 54 | `pre90s/d_megasys1` | `64street` → `stdragon` | **S** hold | `street64Init` / `stdragonInit` → `System1CFrame` / `System1AFrame` | Three revisions: `stdragon` A, `avspirit` B, `64street` C, each with a different `System1…Frame`. No within-revision pair. |
| 55 | `pre90s/d_millipede` | `centiped` → `milliped` | **P** keep | `DrvInitcentiped` / `DrvInit` → `DrvFrame` | Both initialize 6502 and trackball; check POKEY routing and memory windows separately. |
| 56 | `pre90s/d_namcos1` | `tankfrce` → `galaga88` | **F** keep | `TankfrceInit` / `Galaga88Init` → `DrvFrame` | Both reach `DrvInit` with three M6809s, HD63701 and Namco sound. Check bank setup. |
| 57 | `pre90s/d_namcos86` | `hopmappy` → `rthunder` | **P** keep | `HopmappyInit` / `RthunderInit` → `DrvFrame` | `CommonInit(0, 0)` vs `(3, 1)`; compare sub-CPU maps and audio options. |
| 58 | `pre90s/d_pacman` | `mspacman` → `pacman` | **P** `mspacman` → `lizwiz` | `mspacmanInit` / `lizwizInit` → `DrvFrame` | Use two parents, not `pacman`. `MspacmanMap` vs `WoodpekMap`; confirm map and bank differences fit a common Z80 profile. Do not assume `pengo` fits. |
| 59 | `pre90s/d_phoenix` | `phoenix` → `pleiads` | **F** keep | `PhoenixInit` / `PleiadsInit` → `DrvFrame` | Both call `DrvInit(0)`; retain separate sound and input checks. |
| 60 | `pre90s/d_punchout` | `armwrest` → `punchout` | **F** `punchout` → `spnchout` | `PunchoutInit` / `SpnchoutInit` → `DrvFrame` | Matching `CommonInit` arguments and load callback. Revisit Arm Wrestling as a layout variant. |
| 61 | `pre90s/d_qbert` | `krull` → `qbert` | **F** keep | `DrvInit` → `DrvFrame` | Shared 8088 setup. Verify sound-board selection and joystick mapping independently. |
| 62 | `pre90s/d_rallyx` | `locomotn` → `nrallyx` | **P** `rallyx` → `nrallyx` | `DrvInit` / `NrallyxInit` → `DrvFrame` | Same `DrvFrame`; `locomotn` instead uses `JunglerFrame` and `DrvDrawJungler`. New Rally-X is a separate parent but close derivative; review title diversity. |
| 63 | `pre90s/d_skykid` | `drgnbstr` → `skykid` | **F** keep | `DrgnbstrInit` / `DrvInit` → `DrvFrame` | `DrgnbstrInit` enters `DrvInit`; compare scrolling and input setup. |
| 64 | `pre90s/d_snk68` | `ikari3` → `pow` | **P** keep | `ikari3Init` / `powInit` → `DrvFrame` | `DrvInit(3)` vs `(0)`; check rotary control handling and sprite configuration. |
| 65 | `pre90s/d_williams` | `bubbles` → `sinistar` | **F** `robotron` → `joust` | `RobotronInit` / `JoustInit` → `DrvFrame` | Both use `DrvInit(1, 0, 6, 1, 0xc000)`; `sinistar` changes mode and window, `bubbles` remaps NVRAM. |

### Driver keys: Psikyo through Toaplan

| # | Inventory key | Original probes | Review | Source: init → frame | Why / what to check |
| ---: | --- | --- | --- | --- | --- |
| 66 | `psikyo/d_psikyo` | `s1945` → `tengai` | **P** keep | `S1945Init` / `TengaiInit` → `DrvFrame` | Different hardware selectors in `CommonInit`; do not infer identical sound or map from the file. |
| 67 | `psikyo/d_psikyosh` | `gunbird2` → `s1945ii` | **F** `gunbird2` → `s1945iii` | `Gunbird2Init` / `S1945iiiInit` → `DrvFrame` | Both PS5, same `DrvInit` mode and `0x3800000` size, SH-2 and YMF278B. `s1945ii` is PS3-V1; keep PS5V2 separate too. |
| 68 | `pst90s/d_ddragon3` | `ctribe` → `ddragon3` | **P** keep | `CtribeInit` / `DrvInit` → `DrvFrame` | Separate init and draw paths. Compare 68000 maps and audio register placement. |
| 69 | `pst90s/d_gaiden` | `gaiden` → `wildfang` | **C** hold | `DrvInit` → `DrvFrame` | `wildfang` alone is a parent. Shared `DrvInit` does not turn the other set into `shadoww`. |
| 70 | `pst90s/d_legionna` | `godzilla` → `heatbrl` | **P** keep | `GodzillaInit` / `HeatbrlInit` → `DrvFrame` | Both map main RAM at `100800–11ffff` but use different renderers; compare layer controls. |
| 71 | `pst90s/d_namcos2` | `dsaber` → `rthun2` | **F** keep | `DsaberInit` / `Rthun2Init` → `DrvFrame` | Both enter `Namcos2Init`; compare per-set I/O and video setup. |
| 72 | `pst90s/d_nmk16` | `gunnail` → `macross2` | **F** `gunnail` → `macross` | `GunnailInit` / `MacrossInit` → `NMK004Frame` | Both use `NMK004Init` at different clocks (12 vs 10 MHz). Keep `Macross2Frame` and `BjtwinFrame` separate. |
| 73 | `sega/d_segac2` | `columns` → `puyo` | **F** `puyo` → `puyopuy2` | `PuyoInit` / `Puyopuy2Init` → `DrvFrame` | Both registered C2 and enter `SegaC2Init`. `columns` is C; check the conditional UPD7759 path. |
| 74 | `sega/d_zaxxon` | `congo` → `szaxxon` | **S** hold | `CongoInit` / `sZaxxonInit` → `CongoFrame` / `DrvFrame` | Congo has a second Z80, two SN76489As and `CongoFrame`, unlike Super Zaxxon. |
| 75 | `taito/d_qix` | `qix` → `zookeep` | **F** keep | `FourWayInit` → `DrvFrame` | Both use `FourWayInit` → `DrvInit` with dual M6809s. Review Zoo Keeper banking. |
| 76 | `taito/d_taitof3` | `elvactr` → `pbobble3` | **F** keep | `elvactrInit` / `pbobble3Init` → `DrvFrame` | Both pass `f3_24bit_palette_update` to `DrvInit` but select different video parameters. |
| 77 | `taito/d_taitosj` | `elevator` → `junglek` | **F** keep | `elevatorInit` / `junglekInit` → `DrvFrame` | Both call `CommonInit(0, 0, 0)`. Check per-set controls and scrolling. |
| 78 | `taito/d_tnzs` | `arknoid2` → `tnzs` | **F** `arknoid2` → `drtoppel` | `Arknoid2Init` / `DrtoppelInit` → `DrvFrame` | Both use `Type1Init` with different MCU selectors; `tnzs` uses `Type2Init`. |
| 79 | `toaplan/d_slapfght` | `alcon` → `tigerh` | **F** keep | `SlapfighInit` / `TigerhInit` → `DrvFrame` | `TigerhInit` calls `SlapfighInit`; review subsequent changes to Z80 mapping. |
| 80 | `toaplan/d_toaplan1` | `outzone` → `truxton` | **F** keep | `OutzoneInit` / `TruxtonInit` → `DrvFrame` | Same non-DSP schedule and graphics setup with distinct line counts, address bases and sound ports. See [Toaplan schedules](#toaplan-schedules). |
| 81 | `toaplan/d_twincobr` | `fshark` → `twincobr` | **F** keep | `fsharkInit` / `twincobrInit` → `DrvFrame` | `DrvInit(1, 0)` vs `(0, 1)` changes loading, not CPU maps or the three-processor schedule. See [Toaplan schedules](#toaplan-schedules). |

## Profile decisions from the pinned drivers

### Cave timing

For #5, both `DrvFrame` implementations divide a 16 MHz 68000 budget
into 32 slices, but `d_dodonpachi` starts vblank 1,300 cycles before the
end while `d_guwange` uses the Cave blanking-line fraction of 271.5 lines.
Both call `CaveSpriteBuffer` there, but select sprite modes 0 and 1 and
place work RAM at `100000` and `200000`. DoDonPachi mirrors the third
tile window; Guwange doesn't. A shared YMZ280B alone is insufficient.
`d_esprade` comes closer to Guwange's graphics and timing but renders
sound once after dispatch rather than before every even slice.
`d_feversos` uses eight slices and two tile layers. Keep the original
comparison open; don't substitute `donpachi` (two MSM6295s).

### Taito profiles

- **#26 B:** the inventory has a third parent. `BurnDrvSpacedx` (US v2.1)
  registers `PbobbleInit`, not the older revision's path. Pair it with
  Rambo III. In `d_taitob`, both use the 12 MHz 68000, 4 MHz Z80,
  8 MHz YM2610, 200 slices at 60 Hz and TC0180VCU sprite buffering
  after draw. Keep `TetristInitCallback` vs `PbobbleInitCallback`:
  RAM at `800000` vs `900000`, palette at `a00000` vs `800000`,
  IRQs 1/6 vs 5/3 at slices 4/199 (zero-based). `DrvScan` includes
  the optional trackball state for Rambo III. Hit the Ice instead
  uses YM2203 plus MSM6295, pixel RAM at `b00000` and IRQs 6/4.
- **#28 X:** `d_taitox` shares ten slices and a sprite renderer but
  `SupermanInit` overrides the main budget to 9 MHz / 60 and IRQ6,
  schedules the additional C-Chip and uses YM2610. Its registration
  names the separate `cchip` board dependency. Twin Hawk uses 8 MHz / 60,
  IRQ2 and YM2151 without that processor. These are the only two
  inventory sets under this key; keep both on hold.

### Toaplan schedules

- **#80:** in `d_toaplan1`, both use a 10 MHz 68000, a 3.5 MHz Z80
  and YM3812 with IRQ to Z80 line 0. Out Zone uses 282 lines and
  sound ports `00/01`; Truxton uses 270 lines and `60/61`, with an
  extra sound reset on a zero word at `1d0000`. Both configure the
  same graphics offsets. On line 240 the driver asserts enabled IRQ4,
  draws, then buffers sprites and size RAM before the sound slice.
  `DrvScan` includes cycle carry. Neither initializes the optional DSP.
- **#81:** in `d_twincobr`, both map main RAM at `030000` and shared
  Z80 RAM at `8000`. Each of 286 slices dispatches or idles the 7 MHz
  68000, runs the 14 MHz TMS32010 when enabled, then advances the
  timer-driven 3.5 MHz Z80. Line 240 takes an enabled IRQ4 only on
  the running main CPU path. Draw precedes the vblank flag; sprite RAM
  is buffered at frame end. The frame starts with zero cycle totals
  completed; `DrvScan` includes all three processors, YM3812, halt and
  IRQ state. Don't reuse #80's carry or sprite timing.

## Boundaries that affect more than one row

- **Capcom and MVS:** compare `capcom/cps_config.cpp`, `cps_mem.cpp`, `cps_run.cpp`, `ps.cpp` and `qs.cpp` in that directory. #2 is a CPS-1 sound profile, not another mandatory board. CPS-2 shares machinery, not the plain CPS-1 frame. Follow `cps3/cps3run.cpp` separately. For #25 follow `neogeo/neo_run.cpp` (`NeoFrame`, `SendSoundCommand`, `NeoScan`); do not assume MVS firmware or clocks elsewhere.
- **Irem #10:** `dbreed` and `xmultipl` carry M81 labels; `rtype2` carries M82. `hharry` says M81 in the title but M82 in the system field. Keep that conflict open rather than promoting a second pair from those labels.
- **Toaplan singletons:** compare `d_battleg` and `d_batrider` for a possible later cross-file family (Z80, GP9001, YM2151, one vs two MSM6295s). `d_dogyuun` and `d_batsugun` call `ToaInitGP9001` with different modes (2 vs 3). Neither is proof of shared mapping or timing. No singleton merge counted.
- **Promotion gate:** check the actual CPU maps, clocks, sound devices, video latches, scheduler and saved state for both sets. Resolve firmware, controls and dependencies per set. Inspect and freeze the first reference independently before the second. A clone needs explicit dependency and cabinet review; it never supplies its missing parent.

## Clone register

All 585 registrations checked: 556 parent sets and 29 clones. None of the following parent IDs is in this inventory. Arrows here mean **clone → registered parent**, not play order. Includes reserves and singletons.

| Key | Clone → parent |
| --- | --- |
| `SEGA_SYSTEM16A` | `quartet2` → `quartet` |
| `SEGA_SYSTEM18` | `ddcrew2` → `ddcrew` |
| `SNK_NEOGEO` | `samsh5fe` → `samsh5sp` |
| `atari/d_gauntlet` | `gaunt22p` → `gaunt2`; `gauntlet2p` → `gauntlet` |
| `atari/d_rampart` | `rampart2p` → `rampart` |
| `capcom/d_mitchell` | `bbros` → `pang` |
| `dataeast/d_cbuster` | `twocrude` → `cbuster` |
| `dataeast/d_dassault` | `dassault` → `thndzone` |
| `dataeast/d_dec0` | `slyspy` → `secretag` |
| `dataeast/d_deco32` | `nslashers` → `nslasher` |
| `konami/d_gberet` | `rushatck` → `gberet` |
| `konami/d_mainevt` | `mainevt2p` → `mainevt` |
| `konami/d_simpsons` | `simpsons2p` → `simpsons` |
| `konami/d_tmnt` | `punkshot2` → `punkshot`; `ssridersubc` → `ssriders`; `tmnt22pu` → `tmnt2`; `tmnt2pj` → `tmnt` |
| `konami/d_vendetta` | `vendetta2pu` → `vendetta` |
| `konami/d_xmen` | `xmen2pa` → `xmen` |
| `pre90s/d_btime` | `bnj` → `brubber` |
| `pre90s/d_kingofbox` | `ringking` → `kingofb` |
| `pre90s/d_pacman` | `pacman` → `puckman` |
| `pre90s/d_sauro` | `seawolft` → `sauro` |
| `pre90s/d_warpwarp` | `geebeeg` → `geebee` |
| `pre90s/d_xain` | `solrwarr` → `xsleena` |
| `psikyo/d_psikyosh` | `tgm2p` → `tgm2` |
| `pst90s/d_gaiden` | `gaiden` → `shadoww` |
| `taito/d_taitof3` | `gblchmp` → `kaiserkn` |

## Singleton disposition

Hold all 150 original singletons: 138 lone parents need another distinct parent on a reviewed profile; 12 lone clones (†) also need parent review. These counts exclude new gaps created by splits above. Do not pair by vendor, genre or neighboring file. For each file key, the source is the key before any colon. The three `taito/d_taitomisc` probes retain separate init paths.

### Hardware flags and Atari through Konami (57)

| Inventory key | Set | Source: init → frame |
| --- | --- | --- |
| `IREM_M52` | `mpatrol` | `irem/d_m52` · `mpatrolInit` → `DrvFrame` |
| `MIDWAY_WUNIT` | `umk3` | `midway/d_wunit` · `WolfUnitInitUMK3Patch` → `WolfUnitFrame` |
| `SEGA_SYSTEM24` | `gground` | `sega/d_sys24` · `GgroundInit` → `DrvFrame` |
| `atari/d_atarig1` | `pitfight` | `PitfightInit` → `DrvFrame` |
| `atari/d_badlands` | `badlands` | `DrvInit` → `DrvFrame` |
| `atari/d_batman` | `batman` | `DrvInit` → `DrvFrame` |
| `atari/d_blstroid` | `blstroid` | `DrvInit` → `DrvFrame` |
| `atari/d_eprom` | `eprom` | `DrvInit` → `DrvFrame` |
| `atari/d_klax` | `klax` | `DrvInit` → `DrvFrame` |
| `atari/d_missile` | `missile` | `DrvInit` → `DrvFrame` |
| `atari/d_rampart` | `rampart2p` † | `Rampart2pInit` → `DrvFrame` |
| `atari/d_toobin` | `toobin` | `DrvInit` → `DrvFrame` |
| `atari/d_xybots` | `xybots` | `DrvInit` → `DrvFrame` |
| `capcom/d_mitchell` | `bbros` † | `PangInit` → `DrvFrame` |
| `dataeast/d_actfancr` | `actfancr` | `ActfanInit` → `DrvFrame` |
| `dataeast/d_boogwing` | `boogwing` | `DrvInit` → `DrvFrame` |
| `dataeast/d_brkthru` | `brkthru` | `DrvInit` → `DrvFrame` |
| `dataeast/d_cbuster` | `twocrude` † | `DrvInit` → `DrvFrame` |
| `dataeast/d_darkseal` | `darkseal` | `DrvInit` → `DrvFrame` |
| `dataeast/d_dassault` | `dassault` † | `DrvInit` → `DrvFrame` |
| `dataeast/d_dec8` | `ghostb` | `DrvInit` → `DrvFrame` |
| `dataeast/d_deco156` | `hvysmsh` | `HvysmshInit` → `DrvFrame` |
| `dataeast/d_funkyjet` | `funkyjet` | `DrvInit` → `DrvFrame` |
| `dataeast/d_karnov` | `karnov` | `KarnovInit` → `DrvFrame` |
| `dataeast/d_kchamp` | `kchamp` | `KchampInit` → `KchampFrame` |
| `dataeast/d_simpl156` | `osman` | `osmanInit` → `DrvFrame` |
| `dataeast/d_tumblep` | `tumblep` | `DrvInit` → `DrvFrame` |
| `irem/d_m107` | `dsoccr94` | `dsoccr94Init` → `DrvFrame` |
| `konami/d_ajax` | `ajax` | `ajaxInit` → `DrvFrame` |
| `konami/d_aliens` | `aliens` | `DrvInit` → `DrvFrame` |
| `konami/d_asterix` | `asterix` | `DrvInit` → `DrvFrame` |
| `konami/d_circusc` | `circusc` | `DrvInit` → `DrvFrame` |
| `konami/d_contra` | `contra` | `DrvInit` → `DrvFrame` |
| `konami/d_crimfght` | `crimfght` | `DrvInit` → `DrvFrame` |
| `konami/d_fastlane` | `fastlane` | `DrvInit` → `DrvFrame` |
| `konami/d_gijoe` | `gijoe` | `DrvInit` → `DrvFrame` |
| `konami/d_gradius3` | `gradius3` | `DrvInit` → `DrvFrame` |
| `konami/d_gyruss` | `gyruss` | `DrvInit` → `DrvFrame` |
| `konami/d_hcastle` | `hcastle` | `DrvInit` → `DrvFrame` |
| `konami/d_jackal` | `jackal` | `DrvInit` → `DrvFrame` |
| `konami/d_jailbrek` | `jailbrek` | `DrvInit` → `DrvFrame` |
| `konami/d_junofrst` | `junofrst` | `DrvInit` → `DrvFrame` |
| `konami/d_mainevt` | `mainevt2p` † | `mainevtInit` → `DrvFrame` |
| `konami/d_mikie` | `mikie` | `DrvInit` → `DrvFrame` |
| `konami/d_parodius` | `parodius` | `DrvInit` → `DrvFrame` |
| `konami/d_pooyan` | `pooyan` | `DrvInit` → `DrvFrame` |
| `konami/d_rocnrope` | `rocnrope` | `DrvInit` → `DrvFrame` |
| `konami/d_shaolins` | `kicker` | `DrvInit` → `DrvFrame` |
| `konami/d_simpsons` | `simpsons2p` † | `DrvInit` → `DrvFrame` |
| `konami/d_thunderx` | `scontra` | `scontraInit` → `DrvFrame` |
| `konami/d_timeplt` | `timeplt` | `timepltInit` → `DrvFrame` |
| `konami/d_trackfld` | `trackfld` | `DrvInit` → `DrvFrame` |
| `konami/d_twin16` | `vulcan` | `vulcanInit` → `DrvFrame` |
| `konami/d_vendetta` | `vendetta2pu` † | `VendettaInit` → `DrvFrame` |
| `konami/d_xexex` | `xexex` | `DrvInit` → `DrvFrame` |
| `konami/d_xmen` | `xmen2pa` † | `DrvInit` → `DrvFrame` |
| `konami/d_yiear` | `yiear` | `DrvInit` → `DrvFrame` |

### pre90s (58)

| Inventory key | Set | Source: init → frame |
| --- | --- | --- |
| `pre90s/d_1942` | `1942` | `DrvInit` → `DrvFrame` |
| `pre90s/d_alpha68k2` | `gangwars` | `GangwarsInit` → `DrvFrame` |
| `pre90s/d_atetris` | `atetris` | `DrvInit` → `DrvFrame` |
| `pre90s/d_berzerk` | `berzerk` | `BerzerkInit` → `DrvFrame` |
| `pre90s/d_bionicc` | `bionicc` | `DrvInit` → `DrvFrame` |
| `pre90s/d_blktiger` | `blktiger` | `DrvInitMCU` → `DrvFrame` |
| `pre90s/d_bogeyman` | `bogeyman` | `DrvInit` → `DrvFrame` |
| `pre90s/d_bombjack` | `bombjack` | `BombjackInit` → `DrvFrame` |
| `pre90s/d_bwidow` | `bwidow` | `BwidowInit` → `DrvFrame` |
| `pre90s/d_bzone` | `bzone` | `BzoneInit` → `DrvFrame` |
| `pre90s/d_cabal` | `cabal` | `CabalInit` → `DrvFrame` |
| `pre90s/d_ccastles` | `ccastles` | `DrvInit` → `DrvFrame` |
| `pre90s/d_chinagat` | `chinagat` | `DrvInit` → `DrvFrame` |
| `pre90s/d_citycon` | `citycon` | `DrvInit` → `DrvFrame` |
| `pre90s/d_commando` | `commando` | `CommandoInit` → `DrvFrame` |
| `pre90s/d_docastle` | `docastle` | `DrvInit` → `DrvFrame` |
| `pre90s/d_exedexes` | `exedexes` | `DrvInit` → `DrvFrame` |
| `pre90s/d_foodf` | `foodf` | `DrvInit` → `DrvFrame` |
| `pre90s/d_galivan` | `galivan` | `galivanInit` → `DrvFrame` |
| `pre90s/d_gaplus` | `gaplus` | `GaplusInit` → `DrvFrame` |
| `pre90s/d_gng` | `gng` | `GngInit` → `DrvFrame` |
| `pre90s/d_gunsmoke` | `gunsmoke` | `DrvInit` → `DrvFrame` |
| `pre90s/d_invaders` | `invaders` | `Init19` → `DrvFrame` |
| `pre90s/d_jedi` | `jedi` | `DrvInit` → `DrvFrame` |
| `pre90s/d_kangaroo` | `kangaroo` | `kangarooInit` → `DrvFrame` |
| `pre90s/d_kingofbox` | `ringking` † | `RingkingInit` → `DrvFrame` |
| `pre90s/d_kyugo` | `airwolf` | `AirwolfInit` → `DrvFrame` |
| `pre90s/d_mario` | `mario` | `DrvInit` → `DrvFrame` |
| `pre90s/d_mcr68` | `spyhunt2` | `Spyhunt2Init` → `DrvFrame` |
| `pre90s/d_mhavoc` | `mhavoc` | `MhavocInit` → `DrvFrame` |
| `pre90s/d_mrdo` | `mrdo` | `DrvInit` → `DrvFrame` |
| `pre90s/d_ninjakd2` | `ninjakd2` | `Ninjakd2Init` → `DrvFrame` |
| `pre90s/d_nitedrvr` | `nitedrvr` | `DrvInit` → `DrvFrame` |
| `pre90s/d_pacland` | `pacland` | `DrvInit` → `DrvFrame` |
| `pre90s/d_pkunwar` | `ninjakun` | `NinjakunInit` → `NinjakunFrame` |
| `pre90s/d_popeye` | `popeye` | `DrvInitPopeye` → `DrvFrame` |
| `pre90s/d_renegade` | `renegade` | `RenegadeInit` → `DrvFrame` |
| `pre90s/d_sauro` | `seawolft` † | `SauroInit` → `SauroFrame` |
| `pre90s/d_seicross` | `seicross` | `seicrossInit` → `DrvFrame` |
| `pre90s/d_sf` | `sf` | `SfusInit` → `DrvFrame` |
| `pre90s/d_sidearms` | `sidearms` | `SidearmsInit` → `DrvFrame` |
| `pre90s/d_snk` | `ikari` | `IkariInit` → `AthenaFrame` |
| `pre90s/d_snk6502` | `nibbler` | `NibblerInit` → `DrvFrame` |
| `pre90s/d_solomon` | `solomon` | `DrvInit` → `DrvFrame` |
| `pre90s/d_sonson` | `sonson` | `DrvInit` → `DrvFrame` |
| `pre90s/d_srumbler` | `srumbler` | `DrvInit` → `DrvFrame` |
| `pre90s/d_starwars` | `starwars` | `StarwarsInit` → `DrvFrame` |
| `pre90s/d_tecmo` | `rygar` | `RygarInit` → `DrvFrame` |
| `pre90s/d_tempest` | `tempest` | `DrvInit` → `DrvFrame` |
| `pre90s/d_terracre` | `horekid` | `HorekidInit` → `DrvFrame` |
| `pre90s/d_tigeroad` | `tigeroad` | `TigeroadInit` → `DrvFrame` |
| `pre90s/d_toki` | `toki` | `DrvInit` → `DrvFrame` |
| `pre90s/d_toypop` | `liblrabl` | `LiblrablInit` → `DrvFrame` |
| `pre90s/d_vball` | `vball` | `VballInit` → `DrvFrame` |
| `pre90s/d_vicdual` | `carnival` | `CarnivalInit` → `DrvFrame` |
| `pre90s/d_warpwarp` | `geebeeg` † | `GeebeeInit` → `DrvFrame` |
| `pre90s/d_wwfsstar` | `wwfsstar` | `DrvInit` → `DrvFrame` |
| `pre90s/d_xain` | `solrwarr` † | `DrvInit` → `DrvFrame` |

### Psikyo through Toaplan (35)

| Inventory key | Set | Source: init → frame |
| --- | --- | --- |
| `psikyo/d_psikyo4` | `loderndf` | `LoderndfInit` → `DrvFrame` |
| `pst90s/d_aerofgt` | `aerofgt` | `AerofgtInit` → `DrvFrame` |
| `pst90s/d_bloodbro` | `bloodbro` | `DrvInit` → `DrvFrame` |
| `pst90s/d_btoads` | `btoads` | `DrvInit` → `DrvFrame` |
| `pst90s/d_fuukifg2` | `gogomile` | `GogomileInit` → `DrvFrame` |
| `pst90s/d_gaelco` | `biomtoy` | `BiomtoyInit` → `DrvFrame` |
| `pst90s/d_gaelco2` | `aligator` | `aligatorInit` → `DrvFrame` |
| `pst90s/d_gstream` | `gstream` | `DrvInit` → `DrvFrame` |
| `pst90s/d_hyperpac` | `snowbros` | `SnowbrosInit` → `SnowbrosFrame` |
| `pst90s/d_macrossp` | `macrossp` | `macrosspInit` → `DrvFrame` |
| `pst90s/d_namconb1` | `outfxies` | `OutfxiesInit` → `DrvFrame` |
| `pst90s/d_pipedrm` | `pipedrm` | `pipedrmInit` → `DrvFrame` |
| `pst90s/d_raiden2` | `raiden2` | `Raiden2Init` → `DrvFrame` |
| `pst90s/d_shadfrce` | `shadfrce` | `shadfrceInit` → `shadfrceFrame` |
| `pst90s/d_tetrisp2` | `tetrisp2` | `Tetrisp2Init` → `Tetrisp2Frame` |
| `pst90s/d_wwfwfest` | `wwfwfest` | `DrvInit` → `DrvFrame` |
| `sega/d_bankp` | `bankp` | `DrvInit` → `DrvFrame` |
| `sega/d_segae` | `fantzn2` | `DrvFantzn2Init` → `DrvFrame` |
| `sega/d_turbo` | `buckrog` | `BuckrogEncInit` → `BuckrogFrame` |
| `taito/d_arkanoid` | `arkanoid` | `DrvInit` → `DrvFrame` |
| `taito/d_asuka` | `galmedes` | `GalmedesInit` → `EtoFrame` |
| `taito/d_bublbobl` | `bublbobl` | `BublboblInit` → `DrvFrame` |
| `taito/d_chaknpop` | `chaknpop` | `DrvInit` → `DrvFrame` |
| `taito/d_lkage` | `lkage` | `DrvInit` → `DrvFrame` |
| `taito/d_slapshot` | `slapshot` | `SlapshotInit` → `SlapshotFrame` |
| `taito/d_taitomisc:rastan` | `rastan` | `RastanInit` → `TaitoMiscFrame` |
| `taito/d_taitomisc:rbisland` | `rbisland` | `RbislandInit` → `TaitoMiscFrame` |
| `taito/d_taitomisc:volfied` | `volfied` | `VolfiedInit` → `JumpingFrame` |
| `toaplan/d_batrider` | `batrider` | `drvInit` → `drvFrame` |
| `toaplan/d_batsugun` | `batsugun` | `BatsugunInit` → `DrvFrame` |
| `toaplan/d_battleg` | `bgaregga` | `battlegInit` → `DrvFrame` |
| `toaplan/d_dogyuun` | `dogyuun` | `DrvInit` → `DrvFrame` |
| `toaplan/d_fixeight` | `fixeight` | `fixeightInit` → `DrvFrame` |
| `toaplan/d_truxton2` | `truxton2` | `DrvInit` → `DrvFrame` |
| `toaplan/d_vfive` | `grindstm` | `DrvInit` → `DrvFrame` |
