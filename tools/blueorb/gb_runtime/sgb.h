#ifndef GBRT_SGB_H
#define GBRT_SGB_H

#include <stdbool.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct GBContext GBContext;

#define GB_SGB_BORDER_WIDTH  256
#define GB_SGB_BORDER_HEIGHT 224
#define GB_SGB_SCREEN_OFF_X  48
#define GB_SGB_SCREEN_OFF_Y  40

/** Reset Super Game Boy state and auto-enable for DMG+SGB ROMs (0x146 == 0x03, non-CGB). */
void gb_sgb_reset(const GBContext* ctx);

/** True when Super Game Boy enhancements are active for the current ROM. */
bool gb_sgb_is_active(void);

/** True when SGB color palettes are actively colorizing the screen (can be toggled live). */
bool gb_sgb_is_color_enabled(void);

/** Enable or disable SGB colorization live (packets & border state stay tracked in background). */
void gb_sgb_set_color_enabled(bool enabled);

/** True once the ROM has uploaded an illustrated 256x224 SGB border via PCT_TRN. */
bool gb_sgb_has_border(void);

/** Returns the JOYP lower-nibble player ID when (joyp & 0x30) == 0x30 in SGB mode. */
uint8_t gb_sgb_read_joyp_id(void);

/** Feed a CPU write to 0xFF00 (JOYP) into the SGB serial packet decoder. */
void gb_sgb_write_joyp(const GBContext* ctx, uint8_t value);

/** Colorize the 160x144 2-bit DMG shade framebuffer into ARGB8888 using SGB palettes/attrs/mask. */
void gb_sgb_apply_frame(const uint8_t* shade_fb, uint32_t* rgb_fb);

/** Pointer to the 256x224 ARGB8888 illustrated SGB border (valid when gb_sgb_has_border()). */
const uint32_t* gb_sgb_border_rgba(void);

/** Monotonic generation counter incremented whenever the border pixels change. */
uint32_t gb_sgb_border_generation(void);

#ifdef __cplusplus
}
#endif

#endif /* GBRT_SGB_H */
