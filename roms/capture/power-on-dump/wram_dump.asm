; Dumps all of WRAM to cart SRAM right after the boot ROM hands off.
; Nothing writes WRAM before it is read (no stack use outside HRAM).
;
; SRAM image (32 KiB, MBC5 + RAM + battery): the 4 KiB at C000-CFFF, then
; D000-DFFF of WRAM bank 1, 2, ... 7, 4 KiB each, in that order. On a DMG
; (no SVBK) only the first two parts are written; the rest stays as the
; cart's SRAM was.

DEF SVBK EQU $FF70

MACRO DumpBank ; \1 = WRAM bank at D000, also the 4 KiB slot in the image
    ld a, \1
    ldh [SVBK], a
    ld a, \1 / 2
    ld [$4000], a                    ; MBC5 RAM bank, 8 KiB per bank
    ld hl, $D000
    ld de, $A000 + (\1 & 1) * $1000
    ld bc, $1000
    call Copy
ENDM

SECTION "entry", ROM0[$100]
    nop
    jp Start

SECTION "code", ROM0[$150]
Start:
    ld a, $0A
    ld [$0000], a                    ; enable cart RAM
    xor a
    ld [$4000], a
    ld hl, $C000
    ld de, $A000
    ld bc, $1000
    call Copy                        ; C000-CFFF -> image 0000
    DumpBank 1                       ; D000-DFFF (bank 1 on CGB) -> image 1000
    ; SVBK reads back $F8 | bank on a CGB and $FF on a DMG.
    ld a, 2
    ldh [SVBK], a
    ldh a, [SVBK]
    and 7
    cp 2
    jr nz, Done
    DumpBank 2
    DumpBank 3
    DumpBank 4
    DumpBank 5
    DumpBank 6
    DumpBank 7
Done:
    xor a
    ld [$0000], a                    ; disable cart RAM: the save is final
.halt:
    halt
    jr .halt

; HL source, DE destination, BC bytes. Clobbers A.
Copy:
    ld a, [hl+]
    ld [de], a
    inc de
    dec bc
    ld a, b
    or c
    jr nz, Copy
    ret
