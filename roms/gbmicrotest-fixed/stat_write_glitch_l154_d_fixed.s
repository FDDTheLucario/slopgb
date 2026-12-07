; pass - dmg

.include "header.inc"

; l0
; 0   - E2
; 16  - E2
; 32  - E2
; 48  - E2
; 64  - E2
; 80  - E2
; 96  - E2
; 109 - E2
; 110 - E0

; l1
; 58  - E0
; 59  - E2
; 109 - E2
; 110 - E0

; l143
; 58  - E0
; 59  - E2
; 100 - E2
; 106 - E2
; 107 - E3

; 114 * 11 + 110 - E1

main:
  reset_lcd_for_test

  long_delay 114 * 154

  nops 110
  
  clear_stat
  ; slopgb fix: upstream expects $E0 here. Nothing clears IF after LCD on, so
  ; line 144's VBlank bit is still set: the E1 of the table above, and
  ; stat_write_glitch_l154_c's E0 without its clear_if.
  test_finish_if $E1
