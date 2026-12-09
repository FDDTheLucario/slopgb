"""This tree's CPU CGB C noise channel in single speed, as a function of its state after a write
machine cycle: used by sel.py and nsim.py to test candidate write actions."""

def shift(l, narrow):
    bit = ~(l ^ (l >> 1)) & 1
    l = (l >> 1) | (bit << 14)
    if narrow: l = (l & ~0x40) | (bit << 6)
    return l

def run(c, dv, lfsr, reg, n, hide=True):
    """n machine cycles: two 2 MHz edges each, then a PCM34 read (a rise is hidden for the
    machine cycle it happens in)."""
    out = []; since = 9
    r = reg & 7; period = 2 if r == 0 else 4 * r; s = reg >> 4
    for _ in range(n):
        for _ in range(2):
            since += 1
            dv -= 1
            if dv == 0:
                dv = period
                o = c; c = (c + 1) & 0x3FFF
                if s < 14 and (c & ~o) >> s & 1:
                    was = lfsr & 1; lfsr = shift(lfsr, reg & 8)
                    if not was and lfsr & 1: since = 0
        out.append('1' if lfsr & 1 and (since >= 2 or not hide) else '0')
    return ''.join(out)
