; Dumps CGB palette RAM right after the boot ROM hands off: OBJ palette RAM
; (64 bytes) to SRAM $A000-$A03F, BG palette RAM (64 bytes) to $A040-$A07F.
; The LCD is switched off first (palette data ports are blocked in mode 3).
; Each byte is read, then written back unchanged: the write steps the
; auto-incrementing index, a read does not.
;
; CGB-only cart (header $143 = $C0): MBC1 + RAM + battery.

DEF LCDC EQU $FF40
DEF LY   EQU $FF44
DEF BCPS EQU $FF68
DEF BCPD EQU $FF69
DEF OCPS EQU $FF6A
DEF OCPD EQU $FF6B

MACRO DumpPalette ; \1 = index port, \2 = data port; HL = destination
    ld a, $80                        ; index 0, auto-increment on write
    ldh [\1], a
    ld b, 64
.loop\@
    ldh a, [\2]
    ld [hl+], a
    ldh [\2], a
    dec b
    jr nz, .loop\@
ENDM

SECTION "entry", ROM0[$100]
    nop
    jp Start

SECTION "code", ROM0[$150]
Start:
.vblank
    ldh a, [LY]
    cp 144
    jr c, .vblank
    xor a
    ldh [LCDC], a                    ; LCD off
    ld a, $0A
    ld [$0000], a                    ; enable cart RAM
    ld hl, $A000
    DumpPalette OCPS, OCPD
    DumpPalette BCPS, BCPD
    xor a
    ld [$0000], a                    ; disable cart RAM: the save is final
.halt:
    halt
    jr .halt
