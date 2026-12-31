/*
 * BlueOrb Super Game Boy (SGB) Hardware Protocol & Border Renderer
 *
 * Implements the standard Super Game Boy JOYP serial packet protocol,
 * dynamic 4-palette attribute maps, VRAM palette/attribute/border transfers,
 * screen masking (freeze/black/color0), and 256x224 4bpp SNES border rendering
 * using only data supplied by the user's own SGB-enhanced ROM (e.g. Pokémon Red/Green/Blue).
 */

#include "sgb.h"
#include "gbrt.h"

#include <string.h>

#define SGB_SCREEN_W 160
#define SGB_SCREEN_H 144
#define SGB_TILE_COLS 20
#define SGB_TILE_ROWS 18
#define SGB_MAX_PACKETS 7
#define SGB_PACKET_BYTES 16

typedef struct SGBState {
    bool active;
    bool color_enabled;
    bool has_border;
    uint32_t border_gen;

    /* JOYP serial packet receiver */
    bool receiving;
    uint8_t prev_p14_p15;
    int bit_index;
    int packet_index;
    int packet_count;
    uint8_t packets[SGB_MAX_PACKETS * SGB_PACKET_BYTES];

    /* MLT_REQ multiplayer controller ID */
    uint8_t player_mask;    /* 0 = 1p, 1 = 2p, 3 = 4p */
    uint8_t current_player; /* 0..3 */

    /* Active 4 SGB palettes (4 colors each, ARGB8888 + BGR555) */
    uint16_t pal555[4][4];
    uint32_t pal_rgba[4][4];

    /* 20x18 tile attribute map (each entry 0..3) */
    uint8_t attr_map[SGB_TILE_ROWS][SGB_TILE_COLS];

    /* 4 KB system palettes uploaded by PAL_TRN (512 palettes x 4 colors) */
    uint16_t sys_pal[512][4];

    /* 45 Attribute Files uploaded by ATTR_TRN (90 bytes each) */
    uint8_t atf[45][90];

    /* Border 4bpp SNES tile data (256 tiles x 32 bytes = 8192 bytes) */
    uint8_t border_tiles[256 * 32];
    uint8_t border_map[32 * 28 * 2];
    uint16_t border_pal[4][16];
    uint32_t border_rgba[GB_SGB_BORDER_WIDTH * GB_SGB_BORDER_HEIGHT];

    /* MASK_EN mode: 0=cancel, 1=freeze, 2=black, 3=color0 */
    uint8_t mask_mode;
    bool frozen_valid;
    uint32_t frozen_fb[SGB_SCREEN_W * SGB_SCREEN_H];
} SGBState;

static SGBState g_sgb;

static inline uint32_t bgr555_to_argb(uint16_t c) {
    uint32_t r5 = (uint32_t)(c & 0x1Fu);
    uint32_t g5 = (uint32_t)((c >> 5) & 0x1Fu);
    uint32_t b5 = (uint32_t)((c >> 10) & 0x1Fu);
    uint32_t r = (r5 << 3) | (r5 >> 2);
    uint32_t g = (g5 << 3) | (g5 >> 2);
    uint32_t b = (b5 << 3) | (b5 >> 2);
    return 0xFF000000u | (r << 16) | (g << 8) | b;
}

static void sgb_render_border(void);

static void sgb_refresh_pal_rgba(void) {
    uint16_t shared0 = g_sgb.pal555[0][0];
    uint32_t prev_bg = g_sgb.pal_rgba[0][0];
    for (int p = 0; p < 4; p++) {
        g_sgb.pal555[p][0] = shared0;
        for (int c = 0; c < 4; c++) {
            g_sgb.pal_rgba[p][c] = bgr555_to_argb(g_sgb.pal555[p][c]);
        }
    }
    /* Transparent border pixels (cidx == 0) inherit SNES backdrop = shared pal[0][0]. */
    if (g_sgb.has_border && g_sgb.pal_rgba[0][0] != prev_bg) {
        sgb_render_border();
    }
}

static void sgb_set_default_palette(void) {
    /* Classic warm Super Game Boy default palette before the game uploads its own */
    static const uint16_t kDefault[4] = { 0x67BF, 0x265B, 0x10B5, 0x2866 };
    for (int p = 0; p < 4; p++) {
        for (int c = 0; c < 4; c++) {
            g_sgb.pal555[p][c] = kDefault[c];
        }
    }
    sgb_refresh_pal_rgba();
}

static void sgb_apply_atf(uint8_t idx) {
    if (idx >= 45) return;
    const uint8_t* src = g_sgb.atf[idx];
    for (int y = 0; y < SGB_TILE_ROWS; y++) {
        for (int x = 0; x < SGB_TILE_COLS; x++) {
            int byte_idx = y * 5 + (x / 4);
            int shift = 6 - (x % 4) * 2;
            g_sgb.attr_map[y][x] = (uint8_t)((src[byte_idx] >> shift) & 0x03u);
        }
    }
}

/*
 * Reads 4096 bytes (256 tiles of 16 bytes) from GB VRAM in BG tilemap order,
 * matching how the real Super Game Boy captures VRAM data sent via *_TRN commands.
 */
static void sgb_read_vram_transfer(const GBContext* ctx, uint8_t out[4096]) {
    memset(out, 0, 4096);
    if (!ctx || !ctx->vram) return;

    uint8_t lcdc = ctx->io[0x40];
    uint16_t map_base = (lcdc & 0x08u) ? 0x1C00u : 0x1800u; /* 0x9C00 vs 0x9800 */
    bool unsigned_tiles = (lcdc & 0x10u) != 0;

    int out_pos = 0;
    for (int ty = 0; ty < 13 && out_pos < 4096; ty++) {
        for (int tx = 0; tx < 20 && out_pos < 4096; tx++) {
            uint8_t tile_id = ctx->vram[map_base + ty * 32 + tx];
            uint16_t tile_off;
            if (unsigned_tiles) {
                tile_off = (uint16_t)tile_id * 16u;
            } else {
                int16_t signed_id = (int8_t)tile_id;
                tile_off = (uint16_t)(0x1000 + signed_id * 16);
            }
            if ((uint32_t)tile_off + 16u <= 0x2000u) {
                memcpy(out + out_pos, ctx->vram + tile_off, 16);
            }
            out_pos += 16;
        }
    }
}

static void sgb_render_border(void) {
    /* On real SNES Super Game Boy hardware, transparent border pixels (cidx == 0)
     * show SNES CGRAM[0], which is shared Game Boy color 0 (`pal_rgba[0][0]`, e.g. white
     * in Pokémon Blue/Red/Green), NOT `border_pal[0][0]`. */
    uint32_t bg = g_sgb.pal_rgba[0][0];
    for (int i = 0; i < GB_SGB_BORDER_WIDTH * GB_SGB_BORDER_HEIGHT; i++) {
        g_sgb.border_rgba[i] = bg;
    }

    bool any_visible = false;
    for (int ty = 0; ty < 28; ty++) {
        for (int tx = 0; tx < 32; tx++) {
            int map_off = (ty * 32 + tx) * 2;
            uint16_t entry = (uint16_t)g_sgb.border_map[map_off] |
                             ((uint16_t)g_sgb.border_map[map_off + 1] << 8);
            uint8_t tile_idx = (uint8_t)(entry & 0xFFu);
            uint8_t pal_raw = (uint8_t)((entry >> 10) & 0x07u);
            uint8_t pal_idx = (pal_raw >= 4) ? (uint8_t)(pal_raw - 4) : (uint8_t)(pal_raw & 0x03u);
            bool flip_x = (entry & 0x4000u) != 0;
            bool flip_y = (entry & 0x8000u) != 0;

            const uint8_t* tile = &g_sgb.border_tiles[(size_t)tile_idx * 32u];
            for (int py = 0; py < 8; py++) {
                int sy = flip_y ? (7 - py) : py;
                uint8_t p0 = tile[sy * 2 + 0];
                uint8_t p1 = tile[sy * 2 + 1];
                uint8_t p2 = tile[16 + sy * 2 + 0];
                uint8_t p3 = tile[16 + sy * 2 + 1];

                int dst_y = ty * 8 + py;
                for (int px = 0; px < 8; px++) {
                    int sx = flip_x ? px : (7 - px);
                    uint8_t cidx = (uint8_t)(((p0 >> sx) & 1u) |
                                             (((p1 >> sx) & 1u) << 1) |
                                             (((p2 >> sx) & 1u) << 2) |
                                             (((p3 >> sx) & 1u) << 3));
                    int dst_x = tx * 8 + px;
                    if (cidx != 0) {
                        g_sgb.border_rgba[dst_y * GB_SGB_BORDER_WIDTH + dst_x] =
                            bgr555_to_argb(g_sgb.border_pal[pal_idx][cidx]);
                        any_visible = true;
                    }
                }
            }
        }
    }

    if (any_visible) {
        g_sgb.has_border = true;
        g_sgb.border_gen++;
    }
}

static void sgb_exec_command(const GBContext* ctx) {
    const uint8_t* p = g_sgb.packets;
    uint8_t cmd = p[0] >> 3;

    switch (cmd) {
        case 0x00: /* PAL01 */
        case 0x01: /* PAL23 */
        case 0x02: /* PAL03 */
        case 0x03: /* PAL12 */ {
            static const int kPair[4][2] = { {0, 1}, {2, 3}, {0, 3}, {1, 2} };
            int pa = kPair[cmd][0];
            int pb = kPair[cmd][1];
            uint16_t c0 = (uint16_t)p[1] | ((uint16_t)p[2] << 8);
            g_sgb.pal555[0][0] = c0;
            g_sgb.pal555[pa][1] = (uint16_t)p[3] | ((uint16_t)p[4] << 8);
            g_sgb.pal555[pa][2] = (uint16_t)p[5] | ((uint16_t)p[6] << 8);
            g_sgb.pal555[pa][3] = (uint16_t)p[7] | ((uint16_t)p[8] << 8);
            g_sgb.pal555[pb][1] = (uint16_t)p[9] | ((uint16_t)p[10] << 8);
            g_sgb.pal555[pb][2] = (uint16_t)p[11] | ((uint16_t)p[12] << 8);
            g_sgb.pal555[pb][3] = (uint16_t)p[13] | ((uint16_t)p[14] << 8);
            sgb_refresh_pal_rgba();
            break;
        }

        case 0x04: /* ATTR_BLK */ {
            int count = p[1] & 0x1F;
            int off = 2;
            for (int i = 0; i < count && off + 5 < SGB_MAX_PACKETS * SGB_PACKET_BYTES; i++, off += 6) {
                uint8_t ctrl = p[off + 0];
                uint8_t pals = p[off + 1];
                int x1 = p[off + 2] & 0x1F;
                int y1 = p[off + 3] & 0x1F;
                int x2 = p[off + 4] & 0x1F;
                int y2 = p[off + 5] & 0x1F;

                uint8_t pal_in = pals & 0x03u;
                uint8_t pal_edge = (pals >> 2) & 0x03u;
                uint8_t pal_out = (pals >> 4) & 0x03u;

                bool change_in = (ctrl & 0x01u) != 0;
                bool change_edge = (ctrl & 0x02u) != 0;
                bool change_out = (ctrl & 0x04u) != 0;

                if (change_in && !change_edge && !change_out) {
                    change_edge = true;
                    pal_edge = pal_in;
                } else if (change_out && !change_edge && !change_in) {
                    change_edge = true;
                    pal_edge = pal_out;
                }

                for (int y = 0; y < SGB_TILE_ROWS; y++) {
                    for (int x = 0; x < SGB_TILE_COLS; x++) {
                        bool inside = (x > x1 && x < x2 && y > y1 && y < y2);
                        bool outside = (x < x1 || x > x2 || y < y1 || y > y2);
                        bool on_edge = !inside && !outside;
                        if (inside && change_in) {
                            g_sgb.attr_map[y][x] = pal_in;
                        } else if (on_edge && change_edge) {
                            g_sgb.attr_map[y][x] = pal_edge;
                        } else if (outside && change_out) {
                            g_sgb.attr_map[y][x] = pal_out;
                        }
                    }
                }
            }
            break;
        }

        case 0x05: /* ATTR_LIN */ {
            int count = p[1] & 0x7F;
            for (int i = 0; i < count && (2 + i) < SGB_MAX_PACKETS * SGB_PACKET_BYTES; i++) {
                uint8_t b = p[2 + i];
                int line = b & 0x1F;
                uint8_t pal = (b >> 5) & 0x03u;
                bool horiz = (b & 0x80u) != 0;
                if (horiz) {
                    if (line < SGB_TILE_ROWS) {
                        for (int x = 0; x < SGB_TILE_COLS; x++) g_sgb.attr_map[line][x] = pal;
                    }
                } else {
                    if (line < SGB_TILE_COLS) {
                        for (int y = 0; y < SGB_TILE_ROWS; y++) g_sgb.attr_map[y][line] = pal;
                    }
                }
            }
            break;
        }

        case 0x06: /* ATTR_DIV */ {
            uint8_t pal_hi = p[1] & 0x03u;
            uint8_t pal_lo = (p[1] >> 2) & 0x03u;
            uint8_t pal_line = (p[1] >> 4) & 0x03u;
            bool horiz = (p[1] & 0x40u) != 0;
            int split = p[2] & 0x1F;
            for (int y = 0; y < SGB_TILE_ROWS; y++) {
                for (int x = 0; x < SGB_TILE_COLS; x++) {
                    int coord = horiz ? y : x;
                    if (coord < split) g_sgb.attr_map[y][x] = pal_lo;
                    else if (coord > split) g_sgb.attr_map[y][x] = pal_hi;
                    else g_sgb.attr_map[y][x] = pal_line;
                }
            }
            break;
        }

        case 0x07: /* ATTR_CHR */ {
            int x = p[1] & 0x1F;
            int y = p[2] & 0x1F;
            int count = (int)p[3] | ((int)p[4] << 8);
            bool vertical = (p[5] & 0x01u) != 0;
            int max_bits = (SGB_MAX_PACKETS * SGB_PACKET_BYTES - 6) * 4;
            if (count > max_bits) count = max_bits;
            for (int i = 0; i < count; i++) {
                uint8_t b = p[6 + (i / 4)];
                uint8_t pal = (b >> (6 - (i % 4) * 2)) & 0x03u;
                if (x < SGB_TILE_COLS && y < SGB_TILE_ROWS) {
                    g_sgb.attr_map[y][x] = pal;
                }
                if (vertical) {
                    y++;
                    if (y >= SGB_TILE_ROWS) { y = 0; x++; }
                } else {
                    x++;
                    if (x >= SGB_TILE_COLS) { x = 0; y++; }
                }
            }
            break;
        }

        case 0x0A: /* PAL_SET */ {
            for (int i = 0; i < 4; i++) {
                uint16_t idx = ((uint16_t)p[1 + i * 2] | ((uint16_t)p[2 + i * 2] << 8)) & 0x01FFu;
                for (int c = 0; c < 4; c++) {
                    g_sgb.pal555[i][c] = g_sgb.sys_pal[idx][c];
                }
            }
            sgb_refresh_pal_rgba();
            uint8_t flags = p[9];
            if (flags & 0x80u) {
                sgb_apply_atf(flags & 0x3Fu);
            }
            if (flags & 0x40u) {
                g_sgb.mask_mode = 0;
            }
            break;
        }

        case 0x0B: /* PAL_TRN */ {
            uint8_t buf[4096];
            sgb_read_vram_transfer(ctx, buf);
            for (int pal = 0; pal < 512; pal++) {
                for (int c = 0; c < 4; c++) {
                    int off = (pal * 4 + c) * 2;
                    g_sgb.sys_pal[pal][c] = (uint16_t)buf[off] | ((uint16_t)buf[off + 1] << 8);
                }
            }
            break;
        }

        case 0x11: /* MLT_REQ */ {
            g_sgb.player_mask = p[1] & 0x03u;
            if (g_sgb.player_mask == 0) {
                g_sgb.current_player = 0;
            }
            break;
        }

        case 0x13: /* CHR_TRN */ {
            uint8_t buf[4096];
            sgb_read_vram_transfer(ctx, buf);
            int dst_off = (p[1] & 0x01u) ? 4096 : 0;
            memcpy(g_sgb.border_tiles + dst_off, buf, 4096);
            if (g_sgb.has_border) {
                sgb_render_border();
            }
            break;
        }

        case 0x14: /* PCT_TRN */ {
            uint8_t buf[4096];
            sgb_read_vram_transfer(ctx, buf);
            memcpy(g_sgb.border_map, buf, sizeof(g_sgb.border_map));
            for (int pal = 0; pal < 4; pal++) {
                for (int c = 0; c < 16; c++) {
                    int off = 0x800 + (pal * 16 + c) * 2;
                    g_sgb.border_pal[pal][c] = (uint16_t)buf[off] | ((uint16_t)buf[off + 1] << 8);
                }
            }
            sgb_render_border();
            break;
        }

        case 0x15: /* ATTR_TRN */ {
            uint8_t buf[4096];
            sgb_read_vram_transfer(ctx, buf);
            for (int i = 0; i < 45; i++) {
                memcpy(g_sgb.atf[i], buf + i * 90, 90);
            }
            break;
        }

        case 0x16: /* ATTR_SET */ {
            sgb_apply_atf(p[1] & 0x3Fu);
            if (p[1] & 0x40u) {
                g_sgb.mask_mode = 0;
            }
            break;
        }

        case 0x17: /* MASK_EN */ {
            g_sgb.mask_mode = p[1] & 0x03u;
            break;
        }

        default:
            break;
    }
}

void gb_sgb_reset(const GBContext* ctx) {
    memset(&g_sgb, 0, sizeof(g_sgb));
    g_sgb.prev_p14_p15 = 0x30;

    if (ctx && ctx->rom && ctx->rom_size >= 0x150) {
        uint8_t cgb_flag = ctx->rom[0x143];
        uint8_t sgb_flag = ctx->rom[0x146];
        /* Enable SGB automatically for DMG+SGB titles (Red, Green JP, Blue),
           while keeping CGB-enhanced titles (Yellow, Gold, Silver, Crystal) in full GBC color. */
        if (sgb_flag == 0x03u && (cgb_flag & 0x80u) == 0u) {
            g_sgb.active = true;
            g_sgb.color_enabled = true;
            sgb_set_default_palette();
        }
    }
}

bool gb_sgb_is_active(void) {
    return g_sgb.active;
}

bool gb_sgb_is_color_enabled(void) {
    return g_sgb.active && g_sgb.color_enabled;
}

void gb_sgb_set_color_enabled(bool enabled) {
    g_sgb.color_enabled = enabled;
}

bool gb_sgb_has_border(void) {
    return g_sgb.active && g_sgb.has_border;
}

uint8_t gb_sgb_read_joyp_id(void) {
    return (uint8_t)(0xFFu - (g_sgb.current_player & g_sgb.player_mask));
}

void gb_sgb_write_joyp(const GBContext* ctx, uint8_t value) {
    if (!g_sgb.active) return;

    uint8_t sel = value & 0x30u;
    uint8_t prev = g_sgb.prev_p14_p15;
    g_sgb.prev_p14_p15 = sel;

    if (sel == prev) return;

    /* Rising edge on P15 while P14 is high advances SGB multiplayer ID (used by MLT_REQ detection) */
    if (!g_sgb.receiving && g_sgb.player_mask != 0 && prev == 0x10u && sel == 0x30u) {
        g_sgb.current_player = (uint8_t)((g_sgb.current_player + 1u) & g_sgb.player_mask);
    }

    /* RESET pulse: both P14 and P15 pulled low */
    if (sel == 0x00u) {
        g_sgb.receiving = true;
        g_sgb.bit_index = 0;
        if (g_sgb.packet_index == 0) {
            memset(g_sgb.packets, 0, sizeof(g_sgb.packets));
            g_sgb.packet_count = 1;
        }
        return;
    }

    if (!g_sgb.receiving) return;

    /* Ignore idle (0x30) transitions between bits */
    if (sel == 0x30u) return;

    int bit = (sel == 0x10u) ? 1 : 0; /* P14=1,P15=0 -> 1 ; P14=0,P15=1 -> 0 */

    if (g_sgb.bit_index < 128) {
        int byte_pos = g_sgb.packet_index * SGB_PACKET_BYTES + (g_sgb.bit_index / 8);
        if (byte_pos < SGB_MAX_PACKETS * SGB_PACKET_BYTES && bit) {
            g_sgb.packets[byte_pos] |= (uint8_t)(1u << (g_sgb.bit_index & 7));
        }
        g_sgb.bit_index++;
    } else {
        /* 129th bit = stop bit (0) */
        g_sgb.receiving = false;
        g_sgb.bit_index = 0;
        if (g_sgb.packet_index == 0) {
            int cnt = g_sgb.packets[0] & 0x07u;
            if (cnt < 1) cnt = 1;
            if (cnt > SGB_MAX_PACKETS) cnt = SGB_MAX_PACKETS;
            g_sgb.packet_count = cnt;
        }
        g_sgb.packet_index++;
        if (g_sgb.packet_index >= g_sgb.packet_count) {
            sgb_exec_command(ctx);
            g_sgb.packet_index = 0;
            g_sgb.packet_count = 0;
        }
    }
}

void gb_sgb_apply_frame(const uint8_t* shade_fb, uint32_t* rgb_fb) {
    if (!g_sgb.active || !shade_fb || !rgb_fb) return;

    if (g_sgb.mask_mode == 1 && g_sgb.frozen_valid) {
        memcpy(rgb_fb, g_sgb.frozen_fb, sizeof(g_sgb.frozen_fb));
        return;
    }
    if (g_sgb.mask_mode == 2) {
        for (int i = 0; i < SGB_SCREEN_W * SGB_SCREEN_H; i++) {
            rgb_fb[i] = 0xFF000000u;
        }
        return;
    }
    if (g_sgb.mask_mode == 3) {
        uint32_t c0 = g_sgb.pal_rgba[0][0];
        for (int i = 0; i < SGB_SCREEN_W * SGB_SCREEN_H; i++) {
            rgb_fb[i] = c0;
        }
        return;
    }

    for (int y = 0; y < SGB_SCREEN_H; y++) {
        const uint8_t* attr_row = g_sgb.attr_map[y >> 3];
        int row_off = y * SGB_SCREEN_W;
        for (int x = 0; x < SGB_SCREEN_W; x++) {
            uint8_t pal = attr_row[x >> 3] & 0x03u;
            uint8_t shade = shade_fb[row_off + x] & 0x03u;
            uint32_t col = g_sgb.pal_rgba[pal][shade];
            rgb_fb[row_off + x] = col;
            g_sgb.frozen_fb[row_off + x] = col;
        }
    }
    g_sgb.frozen_valid = true;
}

const uint32_t* gb_sgb_border_rgba(void) {
    return g_sgb.border_rgba;
}

uint32_t gb_sgb_border_generation(void) {
    return g_sgb.border_gen;
}
