# Benchmark: baseline

- date: 2026-12-01T18:34:22
- commit: 1e63a0f91516bfb79690180d0654a6dade0ce02f
- rustc: rustc 1.96.0 (ac68faa20 2026-05-25)
- cpu: AMD Ryzen 7 7700 8-Core Processor
- cpus: 16
- kernel: 7.2.6-arch2-1
- governor: powersave
- load_average: [1.029296875, 0.9990234375, 0.61572265625]
- perf_event_paranoid: 2
- uncommitted files: 3

## build

| scenario | clean_s | incremental_s |
|---|---|---|
| release | 13.152 s | 10.192 s |
| debug | 3.944 s | 0.334 s |
| check | 2.947 s | 0.191 s |

| scenario | run_s | tests_passed |
|---|---|---|
| test | 1.052 s | 452 tests |

## size

| scenario | binary_bytes | section.rodata_bytes | section.eh_frame_bytes | section.text_bytes | section.data.rel.ro_bytes | section.data_bytes | section.bss_bytes |
|---|---|---|---|---|---|---|---|
| default | 7.90M B | 6.57M B | 79.28k B | 1.10M B | 39.82k B | 2.64k B | 304 B |
| no_default_features | 6.81M B | 5.49M B | 79.28k B | 1.10M B | 39.34k B | 2.64k B | 304 B |

| scenario | crates |
|---|---|
| dependencies | 48 crates |

| scenario | rust_lines |
|---|---|
| source | 16960 lines |

## startup

| scenario | wall_ms | cpu_ms | max_rss_kb | page_faults | output_bytes | instructions | cycles |
|---|---|---|---|---|---|---|---|
| version | 0.478 ms | 0.479 ms | 2842 KiB | 98 faults | 16 B | 368.93k instr | 307.11k cycles |
| help | 0.469 ms | 0.470 ms | 2848 KiB | 99 faults | 4.26k B | 369.05k instr | 307.99k cycles |
| list | 0.550 ms | 0.552 ms | 5238 KiB | 124 faults | 1.22k B | 486.15k instr | 385.90k cycles |
| list_borders | 0.536 ms | 0.536 ms | 4396 KiB | 118.5 faults | 641 B | 435.05k instr | 374.75k cycles |
| once_piped | 1.281 ms | 1.274 ms | 3764 KiB | 161 faults | 1.96k B | 3.57M instr | 1.38M cycles |
| once | 1.308 ms | 1.297 ms | 3766 KiB | 161 faults | 3.34k B | 3.63M instr | 1.40M cycles |
| once_large_terminal | 1.351 ms | 1.344 ms | 3762 KiB | 161 faults | 7.30k B | 4.10M instr | 1.50M cycles |
| once_no_art | 1.275 ms | 1.268 ms | 3764 KiB | 161 faults | 1.08k B | 3.23M instr | 1.28M cycles |
| once_gray | 1.306 ms | 1.302 ms | 3764 KiB | 161 faults | 3.23k B | 3.80M instr | 1.43M cycles |
| once_anim_small | 1.158 ms | 1.156 ms | 4240 KiB | 138.5 faults | 2.70k B | 1.91M instr | 942.42k cycles |
| once_anim_largest | 9.687 ms | 9.644 ms | 7792 KiB | 899 faults | 4.05k B | 147.38M instr | 37.37M cycles |
| once_all_modules | 2.408 ms | 2.289 ms | 5346 KiB | 569 faults | 3.94k B | 5.98M instr | 2.06M cycles |
| once_5_commands | 3.082 ms | 5.593 ms | 5754 KiB | 1008 faults | 2.69k B | 12.64M instr | 6.91M cycles |
| once_borders_cells | 9.190 ms | 9.156 ms | 15752 KiB | 2868 faults | 7.48k B | 80.55M instr | 22.01M cycles |
| once_borders_image | 11.064 ms | 10.942 ms | 15790 KiB | 2869.5 faults | 89.44k B | 108.31M instr | 30.30M cycles |
| once_fancy | 20.930 ms | 18.703 ms | 16840 KiB | 3688 faults | 79.26k B | 189.16M instr | 55.33M cycles |
| once_style_half | 1.188 ms | 1.180 ms | 3768 KiB | 160 faults | 3.34k B | 3.63M instr | 1.40M cycles |
| once_style_quad | 1.277 ms | 1.272 ms | 3764 KiB | 160 faults | 3.38k B | 3.83M instr | 1.43M cycles |
| once_style_ramp | 1.239 ms | 1.232 ms | 3768 KiB | 159.5 faults | 3.38k B | 3.59M instr | 1.39M cycles |
| once_style_raw | 1.228 ms | 1.220 ms | 3768 KiB | 160 faults | 2.38k B | 3.57M instr | 1.38M cycles |
| once_info_classic | 1.284 ms | 1.282 ms | 3768 KiB | 160 faults | 3.34k B | 3.63M instr | 1.39M cycles |
| once_info_boxed | 8.041 ms | 5.293 ms | 7188 KiB | 1190 faults | 4.04k B | 16.53M instr | 7.37M cycles |
| once_info_tree | 3.930 ms | 2.479 ms | 5424 KiB | 709 faults | 4.56k B | 7.12M instr | 2.79M cycles |
| once_info_sections | 8.352 ms | 5.465 ms | 7208 KiB | 1190 faults | 4.12k B | 16.88M instr | 7.56M cycles |
| once_info_chips | 2.074 ms | 2.066 ms | 5412 KiB | 566 faults | 4.96k B | 5.99M instr | 2.04M cycles |
| once_info_iconic | 2.275 ms | 2.181 ms | 5424 KiB | 566.5 faults | 3.45k B | 5.97M instr | 2.03M cycles |
| once_info_card | 1.221 ms | 1.220 ms | 3768 KiB | 161 faults | 4.08k B | 3.70M instr | 1.43M cycles |
| once_info_minimal | 7.967 ms | 5.178 ms | 7204 KiB | 1189 faults | 2.58k B | 16.45M instr | 7.32M cycles |
| play_2s | 2001.9 ms | 2.669 ms | 3768 KiB | 166 faults | 81.74k B | 6.98M instr | 3.05M cycles |

## runtime

| scenario | cpu_ms_per_s | cpu_us_per_frame | frames_per_s | bytes_per_s | bytes_per_frame | write_calls_per_s | read_calls_per_s | wakeups_per_s | page_faults_per_s | rss_kb | peak_rss_kb | pss_kb | private_dirty_kb | instructions_per_s | instructions_per_frame |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| pin_default | 0.233 ms/s | 19.379 us | 12.000 fps | 40.93k B/s | 3.41k B | 12.000 /s | 0 /s | 12.000 /s | 0 /s | 2260 KiB | 2260 KiB | 1751 KiB | 436 KiB | 1.17M instr/s | 97.15k instr |
| pin_60fps | 2.036 ms/s | 34.170 us | 59.589 fps | 203.23k B/s | 3.41k B | 59.589 /s | 0 /s | 59.589 /s | 0 /s | 2216 KiB | 2216 KiB | 1707 KiB | 436 KiB | 5.81M instr/s | 97.15k instr |
| pin_large_60fps | 3.084 ms/s | 51.756 us | 59.584 fps | 434.95k B/s | 7.30k B | 59.584 /s | 0 /s | 59.584 /s | 0 /s | 2436 KiB | 2436 KiB | 1927 KiB | 640 KiB | 11.77M instr/s | 197.50k instr |
| pin_raw_coloured_60fps | 2.272 ms/s | 38.134 us | 59.590 fps | 246.67k B/s | 4.14k B | 59.590 /s | 0 /s | 59.590 /s | 0.400 /s | 5564 KiB | 5564 KiB | 5055 KiB | 3716 KiB | 5.13M instr/s | 86.09k instr |
| pin_fancy | 0.603 ms/s | 50.262 us | 11.999 fps | 90.10k B/s | 7.51k B | 11.999 /s | 4.800 /s | 13.599 /s | 0 /s | 14400 KiB | 14400 KiB | 13702 KiB | 12172 KiB | 741.72k instr/s | 61.81k instr |
| pin_live | 0.666 ms/s | 55.498 us | 12.000 fps | 40.93k B/s | 3.41k B | 12.000 /s | 37.998 /s | 12.000 /s | 0 /s | 2412 KiB | 2412 KiB | 1903 KiB | 436 KiB | 1.29M instr/s | 107.88k instr |
| interactive_idle | 0.335 ms/s | 27.951 us | 12.199 fps | 41.46k B/s | 3.40k B | 12.000 /s | 0 /s | 12.000 /s | 0 /s | 4044 KiB | 4044 KiB | 2153 KiB | 404 KiB | 1.18M instr/s | 96.64k instr |
| interactive_60fps | 1.589 ms/s | 26.391 us | 60.192 fps | 204.72k B/s | 3.40k B | 59.992 /s | 0 /s | 59.992 /s | 0 /s | 3956 KiB | 3956 KiB | 2054 KiB | 400 KiB | 5.89M instr/s | 97.88k instr |
| interactive_live | 0.871 ms/s | 71.375 us | 12.199 fps | 41.44k B/s | 3.40k B | 12.000 /s | 34.199 /s | 12.000 /s | 0 /s | 3988 KiB | 3988 KiB | 2085 KiB | 404 KiB | 1.29M instr/s | 107.00k instr |

| scenario | cpu_ms_per_s | frames_per_s | bytes_per_s | write_calls_per_s | read_calls_per_s | wakeups_per_s | page_faults_per_s | rss_kb | peak_rss_kb | pss_kb | private_dirty_kb | instructions_per_s |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| pin_hidden | 0.150 ms/s | 0 fps | 0 B/s | 0 /s | 0 /s | 12.000 /s | 0 /s | 2240 KiB | 2240 KiB | 1731 KiB | 420 KiB | 3.29k instr/s |

## latency

| scenario | p50_ms | p95_ms | p99_ms |
|---|---|---|---|
| keystroke | 0.064 ms | 0.237 ms | 0.301 ms |
| keystroke_60fps | 0.159 ms | 0.311 ms | 0.368 ms |
| command_true | 1.304 ms | 1.569 ms | 1.660 ms |
| resize_redraw | 0.301 ms | 0.407 ms | 0.512 ms |
| first_paint_interactive | 2.248 ms | 2.372 ms | 2.450 ms |
| first_paint_pin | 4.134 ms | 4.833 ms | 5.135 ms |

## micro

| scenario | ns | allocs | alloc_bytes | instructions |
|---|---|---|---|---|
| anim/list | 488.7 ns | 35 allocs | 2.17k B | 10.96k instr |
| anim/load/saturn | 40.24 us | 281 allocs | 108.40k B | 934.19k instr |
| anim/load/cat-run | 113.90 us | 264 allocs | 300.25k B | 2.47M instr |
| anim/load/gojo-dance | 7.02 ms | 171.78k allocs | 12.43M B | 149.46M instr |
| anim/scale/cat/half/56x20 | 13.34 us | 18 allocs | 8.02k B | 337.05k instr |
| anim/scale/cat/quad/56x20 | 20.01 us | 18 allocs | 8.02k B | 556.12k instr |
| anim/scale/cat/ramp/56x20 | 13.56 us | 18 allocs | 8.02k B | 295.32k instr |
| anim/scale/cat/raw/56x20 | 11.52 us | 18 allocs | 8.02k B | 295.08k instr |
| anim/scale/cat/half/160x50 | 29.77 us | 32 allocs | 25.54k B | 703.00k instr |
| anim/scale/cat/quad/160x50 | 48.10 us | 32 allocs | 25.54k B | 1.27M instr |
| anim/scale/cat/ramp/160x50 | 32.07 us | 32 allocs | 25.54k B | 635.57k instr |
| anim/scale/cat/raw/160x50 | 18.64 us | 32 allocs | 25.54k B | 451.66k instr |
| anim/scale/gojo/half/56x20 | 9.88 us | 21 allocs | 4.16k B | 259.96k instr |
| anim/scale/gojo/quad/56x20 | 13.54 us | 21 allocs | 4.16k B | 385.29k instr |
| anim/scale/gojo/ramp/56x20 | 9.72 us | 21 allocs | 4.16k B | 227.75k instr |
| anim/scale/gojo/raw/56x20 | 10.30 us | 25 allocs | 5.63k B | 288.32k instr |
| anim/scale/gojo/half/160x50 | 35.64 us | 51 allocs | 23.60k B | 892.11k instr |
| anim/scale/gojo/quad/160x50 | 54.04 us | 51 allocs | 23.60k B | 1.48M instr |
| anim/scale/gojo/ramp/160x50 | 36.25 us | 51 allocs | 23.60k B | 777.29k instr |
| anim/scale/gojo/raw/160x50 | 32.69 us | 54 allocs | 26.29k B | 822.18k instr |
| render/compose/classic | 4.16 us | 39.600 allocs | 10.20k B | 100.22k instr |
| render/info_width/classic | 589.7 ns | 2 allocs | 1.02k B | 13.84k instr |
| render/compose/boxed | 8.45 us | 202.2 allocs | 23.91k B | 182.64k instr |
| render/info_width/boxed | 2.66 us | 99 allocs | 7.47k B | 55.70k instr |
| render/compose/tree | 5.27 us | 82 allocs | 17.93k B | 121.61k instr |
| render/info_width/tree | 640.1 ns | 19 allocs | 2.58k B | 13.62k instr |
| render/compose/sections | 8.26 us | 169.2 allocs | 17.77k B | 167.81k instr |
| render/info_width/sections | 2.70 us | 81 allocs | 6.67k B | 54.19k instr |
| render/compose/chips | 7.69 us | 134.6 allocs | 17.24k B | 163.95k instr |
| render/info_width/chips | 2.65 us | 82 allocs | 6.14k B | 53.17k instr |
| render/compose/iconic | 5.53 us | 96.200 allocs | 14.43k B | 116.35k instr |
| render/info_width/iconic | 1.80 us | 56 allocs | 6.74k B | 34.82k instr |
| render/compose/card | 8.04 us | 133 allocs | 23.82k B | 180.68k instr |
| render/info_width/card | 2.18 us | 74 allocs | 8.20k B | 44.76k instr |
| render/compose/minimal | 6.46 us | 177.2 allocs | 11.61k B | 140.46k instr |
| render/info_width/minimal | 2.44 us | 101 allocs | 2.94k B | 51.64k instr |
| layout/pinned/default | 68.67 us | 97 allocs | 42.34k B | 1.72M instr |
| layout/still/default | 14.03 us | 25 allocs | 10.14k B | 353.40k instr |
| pane/paint_full/default | 1.32 us | 28 allocs | 21.27k B | 25.34k instr |
| pane/paint_unchanged/default | 280.5 ns | 26 allocs | 6.87k B | 5.18k instr |
| pane/paint_next/default | 674.7 ns | 27 allocs | 11.64k B | 12.12k instr |
| frame/compose_and_paint/default | 5.15 us | 66.600 allocs | 21.84k B | 113.32k instr |
| layout/pinned/large | 151.96 us | 167 allocs | 129.94k B | 3.55M instr |
| layout/still/large | 30.57 us | 39 allocs | 27.66k B | 721.35k instr |
| pane/paint_full/large | 1.76 us | 31 allocs | 28.85k B | 30.92k instr |
| pane/paint_unchanged/large | 487.7 ns | 29 allocs | 11.00k B | 6.47k instr |
| pane/paint_next/large | 1.19 us | 31.600 allocs | 28.72k B | 18.99k instr |
| frame/compose_and_paint/large | 9.10 us | 78.610 allocs | 47.29k B | 204.78k instr |
| layout/pinned/nocolor | 68.77 us | 97 allocs | 42.34k B | 1.72M instr |
| layout/still/nocolor | 14.01 us | 25 allocs | 10.14k B | 352.65k instr |
| pane/paint_full/nocolor | 1.16 us | 26 allocs | 9.89k B | 23.85k instr |
| pane/paint_unchanged/nocolor | 237.3 ns | 25 allocs | 5.28k B | 4.61k instr |
| pane/paint_next/nocolor | 616.2 ns | 26 allocs | 9.85k B | 12.07k instr |
| frame/compose_and_paint/nocolor | 3.87 us | 56.800 allocs | 16.97k B | 88.18k instr |
| layout/pinned/gradient_scroll | 68.76 us | 97 allocs | 42.34k B | 1.72M instr |
| layout/still/gradient_scroll | 14.08 us | 25 allocs | 10.14k B | 354.05k instr |
| pane/paint_full/gradient_scroll | 1.40 us | 28 allocs | 21.27k B | 26.11k instr |
| pane/paint_unchanged/gradient_scroll | 270.5 ns | 26 allocs | 6.87k B | 5.14k instr |
| pane/paint_next/gradient_scroll | 652.7 ns | 27 allocs | 11.64k B | 12.32k instr |
| frame/compose_and_paint/gradient_scroll | 5.37 us | 66.600 allocs | 21.84k B | 113.21k instr |
| layout/pinned/raw_coloured | 666.99 us | 1.43k allocs | 340.00k B | 15.50M instr |
| layout/still/raw_coloured | 10.90 us | 32 allocs | 7.75k B | 304.11k instr |
| pane/paint_full/raw_coloured | 1.30 us | 28 allocs | 21.64k B | 24.66k instr |
| pane/paint_unchanged/raw_coloured | 278.7 ns | 26 allocs | 7.24k B | 5.12k instr |
| pane/paint_next/raw_coloured | 741.4 ns | 27.310 allocs | 15.65k B | 13.10k instr |
| frame/compose_and_paint/raw_coloured | 5.52 us | 72.900 allocs | 28.24k B | 101.26k instr |
| layout/pinned/noart | 686.1 ns | 7 allocs | 2.12k B | 15.94k instr |
| layout/still/noart | 685.8 ns | 7 allocs | 2.12k B | 15.95k instr |
| pane/paint_full/noart | 1.23 us | 26 allocs | 4.06k B | 23.83k instr |
| pane/paint_unchanged/noart | 248.3 ns | 26 allocs | 4.06k B | 4.38k instr |
| pane/paint_next/noart | 249.1 ns | 26 allocs | 4.06k B | 4.39k instr |
| frame/compose_and_paint/noart | 1.87 us | 55 allocs | 10.36k B | 45.35k instr |
| border/list | 370.1 ns | 18 allocs | 1.37k B | 6.18k instr |
| border/decode | 864.83 us | 19 allocs | 8.53M B | 17.79M instr |
| border/trimmed | 432.66 us | 1 allocs | 2.78M B | 8.14M instr |
| border/rotated_cw | 403.57 us | 1 allocs | 2.78M B | 8.42M instr |
| border/grayscale | 1.88 ms | 1 allocs | 2.78M B | 38.29M instr |
| border/resized | 1.14 ms | 1 allocs | 192.00k B | 24.43M instr |
| border/dotted | 401.87 us | 1 allocs | 7.68k B | 12.42M instr |
| border/plan_and_frame/cells | 665.40 us | 588 allocs | 57.73k B | 19.48M instr |
| border/plan_and_frame/image | 1.93 ms | 4 allocs | 720.64k B | 41.74M instr |
| border/transmit_and_place | 775.99 us | 109 allocs | 1.27M B | 12.75M instr |
| config/parse_example | 21.95 us | 46 allocs | 131.05k B | 499.34k instr |
| config/default | 67.910 ns | 13 allocs | 324 B | 1.25k instr |
| config/load_file | 26.85 us | 49 allocs | 148.41k B | 522.09k instr |
| cli/parse | 134.7 ns | 11 allocs | 161 B | 2.69k instr |
| color/strip_sgr | 346.4 ns | 1 allocs | 620 B | 9.16k instr |
| fetch/module/os | 3.35 us | 6 allocs | 548 B | 3.18k instr |
| fetch/module/host | 9.68 us | 10 allocs | 8.50k B | 4.81k instr |
| fetch/module/kernel | 3.67 us | 4 allocs | 193 B | 1.97k instr |
| fetch/module/uptime | 4.62 us | 7 allocs | 318 B | 3.92k instr |
| fetch/module/packages | 179.63 us | 1.13k allocs | 23.54k B | 268.68k instr |
| fetch/module/shell | 55.350 ns | 3 allocs | 137 B | 1.02k instr |
| fetch/module/wm | 53.250 ns | 3 allocs | 190 B | 818.3 instr |
| fetch/module/terminal | 11.05 us | 11 allocs | 1.21k B | 7.11k instr |
| fetch/module/cpu | 46.88 us | 11 allocs | 16.66k B | 37.96k instr |
| fetch/module/gpu | 192.12 us | 66 allocs | 1.70M B | 2.25M instr |
| fetch/module/memory | 9.89 us | 13 allocs | 4.26k B | 11.50k instr |
| fetch/module/swap | 10.41 us | 13 allocs | 4.26k B | 23.26k instr |
| fetch/module/disk | 24.46 us | 16 allocs | 8.36k B | 29.20k instr |
| fetch/module/disks | 47.94 us | 30 allocs | 17.20k B | 58.22k instr |
| fetch/module/display | 88.39 us | 22 allocs | 825 B | 8.01k instr |
| fetch/module/font | 3.63 us | 9 allocs | 700 B | 3.65k instr |
| fetch/module/battery | 3.46 us | 3 allocs | 191 B | 1.45k instr |
| fetch/module/temperature | 51.24 us | 51 allocs | 29.86k B | 26.47k instr |
| fetch/module/shell_path | 41.660 ns | 2 allocs | 133 B | 720.3 instr |
| fetch/module/os_age | 687.4 ns | 2 allocs | 128 B | 1.29k instr |
| fetch/module/colors | 166.8 ns | 3 allocs | 408 B | 3.69k instr |
| fetch/title | 3.75 us | 6 allocs | 87 B | 2.83k instr |
| fetch/gather_default | 299.56 us | 1.22k allocs | 66.29k B | 392.95k instr |

