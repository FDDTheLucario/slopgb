/* SameBoy audio verdict for gambatte `_outaudio0/1` rows: run the ROM well past
 * boot, then report whether the unfiltered output over one frame is constant.
 * Usage: sbaudio [--dmg|--cgbc] <rom> */
#include "Core/gb.h"
#include "Core/debugger.h"
#include <stdio.h>
#include <string.h>

static uint32_t pixels[256 * 224];
static unsigned frames;
static int collecting;
static long nsamp, ndiff;
static GB_sample_t first;

static uint32_t rgb_encode(GB_gameboy_t *gb, uint8_t r, uint8_t g, uint8_t b)
{ (void)gb; return ((uint32_t)r << 16) | ((uint32_t)g << 8) | b; }
static void vblank(GB_gameboy_t *gb, GB_vblank_type_t t) { (void)gb; (void)t; frames++; }
static void sample(GB_gameboy_t *gb, GB_sample_t *s)
{
    (void)gb;
    if (!collecting) return;
    if (nsamp == 0) first = *s;
    else if (s->left != first.left || s->right != first.right) ndiff++;
    nsamp++;
}

int main(int argc, char **argv)
{
    GB_model_t model = GB_MODEL_DMG_B;
    const char *boot = "build/bin/tester/dmg_boot.bin", *rom = NULL;
    for (int i = 1; i < argc; i++) {
        if (!strcmp(argv[i], "--dmg")) continue;
        if (!strcmp(argv[i], "--cgbc")) { model = GB_MODEL_CGB_C; boot = "build/bin/tester/cgb_boot.bin"; continue; }
        rom = argv[i];
    }
    GB_gameboy_t gb;
    GB_random_set_enabled(false);
    GB_init(&gb, model);
    GB_load_boot_rom(&gb, boot);
    GB_debugger_set_disabled(&gb, true);
    GB_set_pixels_output(&gb, pixels);
    GB_set_rgb_encode_callback(&gb, rgb_encode);
    GB_set_vblank_callback(&gb, vblank);
    GB_set_sample_rate(&gb, 384000);
    GB_set_highpass_filter_mode(&gb, GB_HIGHPASS_OFF);
    GB_apu_set_sample_callback(&gb, sample);
    if (GB_load_rom(&gb, rom)) { perror("load rom"); return 1; }
    while (frames < 300) GB_run(&gb);
    collecting = 1;
    while (frames < 302) GB_run(&gb);
    printf("%s samples=%ld differing=%ld %s\n", rom, nsamp, ndiff, ndiff ? "SOUND" : "SILENT");
    GB_free(&gb);
    return 0;
}
