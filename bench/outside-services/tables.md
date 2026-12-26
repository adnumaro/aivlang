| Author | Model calls | Tool calls | New input | Cache writes | Cache reads | All input | Output | of it thinking | Active time |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `a12-1` | 29 | 106 | 60 | 132,352 | 3,422,149 | 3,554,561 | 36,271 | 12,401 | 5 min 32 s |
| `a12-2` | 24 | 80 | 50 | 172,316 | 3,505,149 | 3,677,515 | 32,226 | 12,453 | 4 min 41 s |
| `a12-3` | 25 | 91 | 52 | 149,603 | 3,282,368 | 3,432,023 | 33,262 | 10,468 | 4 min 49 s |
| `a3-1` | 26 | 75 | 52 | 148,578 | 3,391,964 | 3,540,594 | 24,553 | 9,808 | 3 min 38 s |
| `a3-2` | 26 | 74 | 52 | 159,646 | 3,629,587 | 3,789,285 | 28,047 | 11,054 | 4 min 07 s |
| `a3-3` | 27 | 79 | 54 | 158,070 | 3,775,075 | 3,933,199 | 25,369 | 9,690 | 3 min 49 s |
| `ts-1` | 8 | 24 | 16 | 69,920 | 650,269 | 720,205 | 11,016 | 3,260 | 1 min 41 s |
| `ts-2` | 8 | 21 | 16 | 71,796 | 654,636 | 726,448 | 12,105 | 4,105 | 1 min 48 s |
| `ts-3` | 7 | 22 | 14 | 72,612 | 558,468 | 631,094 | 12,696 | 5,183 | 2 min 06 s |

| Author | Lessons and help, first read | Documents, first read | Learning in all calls | Share of all input | Share without the client's load |
| --- | --- | --- | --- | --- | --- |
| `a12-1` | 9,894 | 19,156 | 556,871 | 15.7 % | 33.8 % |
| `a12-2` | 8,971 | 65,401 | 1,271,209 | 34.6 % | 60.6 % |
| `a12-3` | 9,383 | 42,308 | 859,019 | 25.0 % | 48.1 % |
| `a3-1` | 7,436 | 52,998 | 1,042,808 | 29.5 % | 57.0 % |
| `a3-2` | 10,356 | 60,357 | 1,266,466 | 33.4 % | 60.9 % |
| `a3-3` | 6,883 | 62,130 | 1,280,166 | 32.5 % | 59.4 % |
| `ts-1` | 0 | 0 | 0 | 0.0 % | 0.0 % |
| `ts-2` | 0 | 0 | 0 | 0.0 % | 0.0 % |
| `ts-3` | 0 | 0 | 0 | 0.0 % | 0.0 % |

| Author | Attempts | Failed | In order (P passed, F failed) | Diagnostics | P007 for a colon | Headers that reached a file, with parameters | Lines of source |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `a12-1` | 16 | 5 | form FFPPPPPP, check PFFPP, run FPP | U003 ×2, P007 ×2, P009 ×1, T001 ×1, U006 ×1 | 0 | 35, 32 | 194 |
| `a12-2` | 12 | 3 | form FFPPP, check PFPPP, run PP | U003 ×2, P007 ×1, T001 ×1 | 0 | 52, 38 | 180 |
| `a12-3` | 16 | 4 | form FFPPPFP, check PFPPPPP, run PP | U003 ×2, U001 ×1, P007 ×1 | 0 | 29, 25 | 187 |
| `a3-1` | 8 | 4 | check FFFPP, run PFP | N101 ×4 | – | 24, 20 | 191 |
| `a3-2` | 7 | 4 | context FFFF, check P, run PP | N101 ×4 | – | 19, 15 | 178 |
| `a3-3` | 9 | 6 | check FFFFPFFP, run P | N101 ×4, T001 ×2 | – | 24, 21 | 189 |
| `ts-1` | 4 | 0 | tsc P, test P, run PP | none | – | – | 202 |
| `ts-2` | 3 | 0 | tsc P, test P, run P | none | – | – | 147 |
| `ts-3` | 3 | 0 | tsc P, test P, run P | none | – | – | 138 |

| Arm | Median input | Total input | Median output | Total output | Median input without the client's load | Learning, share of input | Attempts, failed | Median active time |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Aiv dev.12, contract and approver | 3,554,561 | 10,664,099 | 33,262 | 101,759 | 1,787,298 | 25.2 % | 44, 12 | 4 min 49 s |
| Aiv dev.3, table | 3,789,285 | 11,263,078 | 25,369 | 77,969 | 2,078,823 | 31.9 % | 24, 14 | 3 min 49 s |
| TypeScript | 720,205 | 2,077,747 | 12,105 | 35,817 | 193,941 | 0.0 % | 10, 0 | 1 min 48 s |

| Approver of | Model calls | Input for the author's work | Output | Input for the four tests | Output | All input | of it cached | Longest single result, o200k |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `a12-1` | 26 | 1,349,067 | 11,850 | 2,623,920 | 8,966 | 3,972,987 | 94.9 % | 40,053 |
| `a12-2` | 26 | 1,129,026 | 11,611 | 2,698,921 | 8,836 | 3,827,947 | 94.7 % | 39,932 |
| `a12-3` | 31 | 1,930,565 | 12,575 | 2,236,767 | 9,785 | 4,167,332 | 95.9 % | 5,550 |
| **All three** |  | 4,408,658 | 36,036 | 7,559,608 | 27,587 | 11,968,266 |  |  |

TOTAL trial {'all_input_tokens': '35,973,190', 'cache_creation_input_tokens': '1,707,616', 'cache_read_input_tokens': '34,265,018', 'output_tokens': '279,168'} cached 95.3 %

TOTAL pilots {'all_input_tokens': '12,353,540', 'cache_creation_input_tokens': '641,696', 'cache_read_input_tokens': '11,711,652', 'output_tokens': '108,248'} cached 94.8 %

TOTAL both {'all_input_tokens': '48,326,730', 'cache_creation_input_tokens': '2,349,312', 'cache_read_input_tokens': '45,976,670', 'output_tokens': '387,416'} cached 95.1 %
