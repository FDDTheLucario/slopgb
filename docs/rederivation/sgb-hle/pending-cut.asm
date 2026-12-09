; Probe for docs/rederivation/sgb-hle.md, De-bias (the pending command across
; a malformed packet). Build one variant per question with rgbds:
;   rgbasm -DPENDING -DCUT=1 -o p.o pending-cut.asm && rgblink -o p.gb p.o \
;     && rgbfix -v -s -l 0x33 -p 0 p.gb
; CUT = data bits sent after the start (0, 1, 64, 128); -DBADSTOP adds a 1 in
; the stop slot after 128 bits; leave out -DPENDING for the control.
;
; A two-packet command left pending, then a malformed packet (CUT bits then a
; start; or BADSTOP: 128 bits and a 1 in the stop slot), then MLT_REQ 1, one
; P15 rise, and a P1 read stored at $C000. $FE = the MLT_REQ ran as its own
; command (the pending one was dropped); $FF = it completed the pending one.
DEF P1 EQU $FF00

SECTION "entry", ROM0[$100]
    nop
    jp Start
    ds $150 - @, 0

SECTION "main", ROM0[$150]
Start:
    di
    ld sp, $DFFF
    IF DEF(PENDING)
    ld hl, AttrBlk2
    call Send
    call Wait
    ENDC
    ld a, $00
    ldh [P1], a
    ld a, $30
    ldh [P1], a
    REPT CUT
    ld a, $10
    ldh [P1], a
    ld a, $30
    ldh [P1], a
    ENDR
    IF DEF(BADSTOP)
    ld a, $10
    ldh [P1], a
    ld a, $30
    ldh [P1], a
    ENDC
    ld hl, MltReq1
    call Send
    call Wait
    ld a, $10
    ldh [P1], a
    ld a, $30
    ldh [P1], a
    ldh a, [P1]
    ld [$C000], a
.done:
    jr .done

; Send the 16 bytes at HL as one packet: start, 128 bits LSB first, stop 0.
Send:
    ld a, $00
    ldh [P1], a
    ld a, $30
    ldh [P1], a
    ld d, 16
.byte:
    ld a, [hl+]
    ld e, a
    ld c, 8
.bit:
    ld a, $20
    bit 0, e
    jr z, .zero
    ld a, $10
.zero:
    ldh [P1], a
    ld a, $30
    ldh [P1], a
    srl e
    dec c
    jr nz, .bit
    dec d
    jr nz, .byte
    ld a, $20
    ldh [P1], a
    ld a, $30
    ldh [P1], a
    ret

; About four frames.
Wait:
    ld bc, 7000
.loop:
    nop
    nop
    nop
    dec bc
    ld a, b
    or c
    jr nz, .loop
    ret

AttrBlk2:
    db $22, $01, $07, $15, $01, $02, $03, $04, 0, 0, 0, 0, 0, 0, 0, 0
MltReq1:
    db $89, $01, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0
