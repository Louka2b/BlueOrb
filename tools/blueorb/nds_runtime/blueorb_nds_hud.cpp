#include "blueorb_nds_hud.h"

#include "imgui.h"
#include "imgui_impl_sdl2.h"
#include "imgui_impl_sdlrenderer2.h"

#define STB_IMAGE_STATIC
#define STB_IMAGE_IMPLEMENTATION
#define STBI_ONLY_PNG
#include "../../third_party/recomp-ui/src/third_party/stb_image.h"

#include <algorithm>
#include <array>
#include <cctype>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <string>

#if defined(_WIN32)
#ifndef NOMINMAX
#define NOMINMAX
#endif
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <windows.h>
#else
#include <unistd.h>
#endif

namespace {

bool g_hud_ready = false;
bool g_hud_open = false;
bool g_show_fps = false;
bool g_settings_loaded = false;
bool g_settings_dirty = false;
int g_active_tab = 0; // 0=Game, 1=Video, 2=Audio, 3=Controllers, 4=Cheats, 5=General
SDL_Window* g_hud_window = nullptr;
SDL_Renderer* g_hud_renderer = nullptr;
struct CtrlTex {
    SDL_Texture* tex = nullptr;
    int w = 0;
    int h = 0;
    bool tried = false;
};
CtrlTex g_ctrl_tex[6]{};
std::string g_game_title = "Nintendo DS";
std::string g_launcher_exe;

double g_fps_value = 60.0;
int g_fps_frames = 0;
std::chrono::steady_clock::time_point g_fps_last = std::chrono::steady_clock::now();
bool g_last_ff_state = false;
std::chrono::steady_clock::time_point g_ff_toast_until{};
bool g_ff_toast_on = false;

const ImVec4 kSapphire(0.118f, 0.565f, 1.0f, 0.96f);
const ImVec4 kSapphireHover(0.22f, 0.64f, 1.0f, 1.0f);
const ImVec4 kAccentCyan(0.32f, 0.80f, 1.0f, 1.0f);
const ImVec4 kTextPrimary(0.95f, 0.965f, 0.99f, 1.0f);
const ImVec4 kTextSecondary(0.62f, 0.68f, 0.80f, 1.0f);
const ImVec4 kTextMuted(0.48f, 0.54f, 0.66f, 1.0f);

void apply_blueorb_dark_glass_style() {
    ImGui::StyleColorsDark();
    ImGuiStyle& style = ImGui::GetStyle();
    style.WindowRounding = 16.0f;
    style.ChildRounding = 12.0f;
    style.FrameRounding = 8.0f;
    style.PopupRounding = 10.0f;
    style.ScrollbarRounding = 8.0f;
    style.GrabRounding = 7.0f;
    style.TabRounding = 8.0f;
    style.WindowPadding = ImVec2(18.0f, 16.0f);
    style.FramePadding = ImVec2(10.0f, 6.0f);
    style.ItemSpacing = ImVec2(10.0f, 8.0f);
    style.WindowBorderSize = 1.2f;
    style.FrameBorderSize = 1.0f;
    style.ChildBorderSize = 1.0f;

    ImVec4* c = style.Colors;
    c[ImGuiCol_WindowBg] = ImVec4(0.067f, 0.078f, 0.114f, 0.96f);
    c[ImGuiCol_ChildBg] = ImVec4(0.098f, 0.114f, 0.162f, 0.90f);
    c[ImGuiCol_PopupBg] = ImVec4(0.08f, 0.095f, 0.135f, 0.97f);
    c[ImGuiCol_Border] = ImVec4(1.0f, 1.0f, 1.0f, 0.13f);
    c[ImGuiCol_FrameBg] = ImVec4(0.135f, 0.16f, 0.225f, 0.92f);
    c[ImGuiCol_FrameBgHovered] = ImVec4(0.18f, 0.22f, 0.30f, 0.96f);
    c[ImGuiCol_FrameBgActive] = ImVec4(0.12f, 0.56f, 1.0f, 0.45f);
    c[ImGuiCol_Button] = ImVec4(0.155f, 0.185f, 0.26f, 0.92f);
    c[ImGuiCol_ButtonHovered] = ImVec4(0.22f, 0.265f, 0.365f, 0.98f);
    c[ImGuiCol_ButtonActive] = kSapphire;
    c[ImGuiCol_CheckMark] = kSapphire;
    c[ImGuiCol_SliderGrab] = kSapphire;
    c[ImGuiCol_SliderGrabActive] = kSapphireHover;
    c[ImGuiCol_Header] = ImVec4(0.118f, 0.565f, 1.0f, 0.35f);
    c[ImGuiCol_HeaderHovered] = ImVec4(0.118f, 0.565f, 1.0f, 0.55f);
    c[ImGuiCol_HeaderActive] = ImVec4(0.118f, 0.565f, 1.0f, 0.80f);
    c[ImGuiCol_Text] = kTextPrimary;
    c[ImGuiCol_TextDisabled] = kTextMuted;
}

void relaunch_blueorb_launcher() {
    if (g_launcher_exe.empty()) return;
#if defined(_WIN32)
    std::string cmd = "\"" + g_launcher_exe + "\"";
    STARTUPINFOA si{};
    si.cb = sizeof(si);
    PROCESS_INFORMATION pi{};
    if (CreateProcessA(nullptr, cmd.data(), nullptr, nullptr, FALSE,
                       DETACHED_PROCESS, nullptr, nullptr, &si, &pi)) {
        CloseHandle(pi.hProcess);
        CloseHandle(pi.hThread);
    }
#else
    if (fork() == 0) {
        setsid();
        execl(g_launcher_exe.c_str(), g_launcher_exe.c_str(), (char*)nullptr);
        _exit(1);
    }
#endif
}

bool draw_pill_button(const char* label, bool active, float width, float height = 30.0f) {
    if (active) {
        ImGui::PushStyleColor(ImGuiCol_Button, kSapphire);
        ImGui::PushStyleColor(ImGuiCol_ButtonHovered, kSapphireHover);
        ImGui::PushStyleColor(ImGuiCol_Border, ImVec4(0.65f, 0.84f, 1.0f, 0.55f));
    } else {
        ImGui::PushStyleColor(ImGuiCol_Button, ImVec4(0.115f, 0.14f, 0.205f, 0.88f));
        ImGui::PushStyleColor(ImGuiCol_ButtonHovered, ImVec4(0.18f, 0.215f, 0.30f, 0.96f));
        ImGui::PushStyleColor(ImGuiCol_Border, ImVec4(1.0f, 1.0f, 1.0f, 0.10f));
    }
    const bool clicked = ImGui::Button(label, ImVec2(width, height));
    ImGui::PopStyleColor(3);
    return clicked;
}

bool draw_primary_button(const char* label, float width, float height = 34.0f) {
    ImGui::PushStyleColor(ImGuiCol_Button, kSapphire);
    ImGui::PushStyleColor(ImGuiCol_ButtonHovered, kSapphireHover);
    ImGui::PushStyleColor(ImGuiCol_Border, ImVec4(0.65f, 0.84f, 1.0f, 0.55f));
    const bool clicked = ImGui::Button(label, ImVec2(width, height));
    ImGui::PopStyleColor(3);
    return clicked;
}

bool draw_danger_button(const char* label, float width, float height = 34.0f) {
    ImGui::PushStyleColor(ImGuiCol_Button, ImVec4(0.58f, 0.15f, 0.20f, 0.94f));
    ImGui::PushStyleColor(ImGuiCol_ButtonHovered, ImVec4(0.74f, 0.20f, 0.26f, 1.0f));
    ImGui::PushStyleColor(ImGuiCol_Border, ImVec4(1.0f, 0.50f, 0.55f, 0.40f));
    const bool clicked = ImGui::Button(label, ImVec2(width, height));
    ImGui::PopStyleColor(3);
    return clicked;
}

bool draw_apple_toggle_row(const char* id, const char* title, const char* desc, bool* value) {
    ImGui::PushID(id);
    const float avail_w = ImGui::GetContentRegionAvail().x;
    const float sw_w = 40.0f;
    const float sw_h = 22.0f;
    const float row_h = desc && desc[0] ? 38.0f : 28.0f;
    const ImVec2 p0 = ImGui::GetCursorScreenPos();
    ImGui::InvisibleButton("##tog", ImVec2(avail_w, row_h));
    const bool clicked = ImGui::IsItemClicked();
    if (clicked && value) *value = !(*value);
    const bool on = value && *value;

    ImDrawList* dl = ImGui::GetWindowDrawList();
    dl->AddText(ImVec2(p0.x, p0.y + (desc && desc[0] ? 1.0f : 4.0f)),
                ImGui::GetColorU32(kTextPrimary), title);
    if (desc && desc[0]) {
        dl->AddText(ImVec2(p0.x, p0.y + 19.0f),
                    ImGui::GetColorU32(kTextMuted), desc);
    }

    const ImVec2 sw_min(p0.x + avail_w - sw_w, p0.y + (row_h - sw_h) * 0.5f);
    const ImVec2 sw_max(sw_min.x + sw_w, sw_min.y + sw_h);
    const ImU32 track_col = on ? IM_COL32(30, 144, 255, 245) : IM_COL32(54, 62, 82, 220);
    dl->AddRectFilled(sw_min, sw_max, track_col, sw_h * 0.5f);
    dl->AddRect(sw_min, sw_max, IM_COL32(255, 255, 255, on ? 90 : 38), sw_h * 0.5f, 0, 1.0f);
    const float knob_r = (sw_h - 6.0f) * 0.5f;
    const float knob_x = on ? (sw_max.x - 3.0f - knob_r) : (sw_min.x + 3.0f + knob_r);
    dl->AddCircleFilled(ImVec2(knob_x, sw_min.y + sw_h * 0.5f), knob_r, IM_COL32(250, 252, 255, 255));
    ImGui::PopID();
    return clicked;
}

bool draw_layout_card(const char* id, const char* title, const char* sub, int icon_kind, bool selected, float w) {
    ImGui::PushID(id);
    const float h = 56.0f;
    const ImVec2 p0 = ImGui::GetCursorScreenPos();
    ImGui::InvisibleButton("##lcard", ImVec2(w, h));
    const bool clicked = ImGui::IsItemClicked();
    const bool hovered = ImGui::IsItemHovered();

    ImDrawList* dl = ImGui::GetWindowDrawList();
    const ImVec2 p1(p0.x + w, p0.y + h);
    const ImU32 bg = selected ? IM_COL32(30, 144, 255, 58)
                   : hovered  ? IM_COL32(46, 56, 80, 230)
                              : IM_COL32(26, 32, 48, 224);
    const ImU32 brd = selected ? IM_COL32(30, 144, 255, 240)
                               : IM_COL32(255, 255, 255, hovered ? 52 : 26);
    dl->AddRectFilled(p0, p1, bg, 10.0f);
    dl->AddRect(p0, p1, brd, 10.0f, 0, selected ? 1.5f : 1.0f);

    // Draw mini screen layout diagram icon (same as 3DS controller_ui::screen_layout_card)
    const ImVec2 ic(p0.x + 12.0f, p0.y + 12.0f);
    const ImU32 scr_fill = selected ? IM_COL32(72, 178, 255, 220) : IM_COL32(150, 166, 198, 175);
    const ImU32 scr_sub  = selected ? IM_COL32(72, 178, 255, 130) : IM_COL32(150, 166, 198, 105);
    if (icon_kind == 0) { // Large Top (3DS default: big left + small right, no overlap)
        dl->AddRectFilled(ImVec2(ic.x, ic.y + 3), ImVec2(ic.x + 20, ic.y + 27), scr_fill, 2.5f);
        dl->AddRectFilled(ImVec2(ic.x + 22, ic.y + 9), ImVec2(ic.x + 33, ic.y + 21), scr_sub, 2.0f);
    } else if (icon_kind == 1) { // Stacked
        dl->AddRectFilled(ImVec2(ic.x + 6, ic.y), ImVec2(ic.x + 26, ic.y + 14), scr_fill, 2.5f);
        dl->AddRectFilled(ImVec2(ic.x + 6, ic.y + 17), ImVec2(ic.x + 26, ic.y + 31), scr_sub, 2.5f);
    } else if (icon_kind == 2) { // Side by Side
        dl->AddRectFilled(ImVec2(ic.x, ic.y + 6), ImVec2(ic.x + 15, ic.y + 24), scr_fill, 2.5f);
        dl->AddRectFilled(ImVec2(ic.x + 17, ic.y + 6), ImVec2(ic.x + 32, ic.y + 24), scr_sub, 2.5f);
    } else if (icon_kind == 3) { // Separate Windows (detached)
        dl->AddRectFilled(ImVec2(ic.x, ic.y + 4), ImVec2(ic.x + 13, ic.y + 22), scr_fill, 2.0f);
        dl->AddRect(ImVec2(ic.x + 18, ic.y + 8), ImVec2(ic.x + 32, ic.y + 26), scr_fill, 2.0f, 0, 1.5f);
        dl->AddRectFilled(ImVec2(ic.x + 19, ic.y + 9), ImVec2(ic.x + 31, ic.y + 25), scr_sub, 1.5f);
    } else if (icon_kind == 4) { // Top Only
        dl->AddRectFilled(ImVec2(ic.x + 2, ic.y + 4), ImVec2(ic.x + 30, ic.y + 26), scr_fill, 2.5f);
    } else { // Bottom Only
        dl->AddRectFilled(ImVec2(ic.x + 2, ic.y + 4), ImVec2(ic.x + 30, ic.y + 26), scr_sub, 2.5f);
        dl->AddRect(ImVec2(ic.x + 2, ic.y + 4), ImVec2(ic.x + 30, ic.y + 26), scr_fill, 2.5f, 0, 1.5f);
    }

    dl->AddText(ImVec2(p0.x + 54.0f, p0.y + 10.0f), ImGui::GetColorU32(kTextPrimary), title);
    dl->AddText(ImVec2(p0.x + 54.0f, p0.y + 30.0f), ImGui::GetColorU32(kTextSecondary), sub);
    ImGui::PopID();
    return clicked;
}

void begin_frosted_card(const char* id, float height) {
    ImGui::PushStyleVar(ImGuiStyleVar_WindowPadding, ImVec2(14.0f, 12.0f));
    ImGui::BeginChild(id, ImVec2(-1.0f, height), true, ImGuiWindowFlags_NoScrollbar);
}

void end_frosted_card() {
    ImGui::EndChild();
    ImGui::PopStyleVar();
}

void draw_section_title(const char* title, const char* right_badge = nullptr) {
    ImGui::TextColored(kTextPrimary, "%s", title);
    if (right_badge && right_badge[0]) {
        const float tw = ImGui::CalcTextSize(right_badge).x;
        ImGui::SameLine(std::max(0.0f, ImGui::GetContentRegionAvail().x + ImGui::GetCursorPosX() - tw));
        ImGui::TextColored(kAccentCyan, "%s", right_badge);
    }
    ImGui::Spacing();
}

}  // namespace

void blueorb_nds_hud_init(SDL_Window* window, SDL_Renderer* renderer) {
    if (g_hud_ready || !window || !renderer) return;
    g_hud_window = window;
    g_hud_renderer = renderer;

    if (const char* t = std::getenv("BLUEORB_GAME_TITLE"); t && t[0]) {
        g_game_title = t;
        std::string full = g_game_title + " — BlueOrb";
        SDL_SetWindowTitle(window, full.c_str());
    }
    if (const char* l = std::getenv("BLUEORB_LAUNCHER_EXE"); l && l[0]) {
        g_launcher_exe = l;
    }

    IMGUI_CHECKVERSION();
    ImGui::CreateContext();
    ImGuiIO& io = ImGui::GetIO();
    io.IniFilename = nullptr;
    io.ConfigFlags |= ImGuiConfigFlags_NavEnableKeyboard;
    // Load crisp system sans-serif font (San Francisco on macOS, Segoe UI on Windows, DejaVu on Linux)
    ImFontConfig fc{};
    fc.OversampleH = 2;
    fc.OversampleV = 2;
    const char* font_candidates[] = {
#if defined(__APPLE__)
        "/System/Library/Fonts/SFNS.ttf",
        "/System/Library/Fonts/Supplemental/Arial.ttf",
#elif defined(_WIN32)
        "C:\\Windows\\Fonts\\segoeui.ttf",
        "C:\\Windows\\Fonts\\arial.ttf",
#else
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/TTF/DejaVuSans.ttf",
#endif
    };
    for (const char* fp : font_candidates) {
        if (FILE* f = std::fopen(fp, "rb")) {
            std::fclose(f);
            io.Fonts->AddFontFromFileTTF(fp, 15.0f, &fc);
            break;
        }
    }
    apply_blueorb_dark_glass_style();
    ImGui_ImplSDL2_InitForSDLRenderer(window, renderer);
    ImGui_ImplSDLRenderer2_Init(renderer);
    g_hud_ready = true;
}

void blueorb_nds_hud_shutdown() {
    if (!g_hud_ready) return;
    for (auto& slot : g_ctrl_tex) {
        if (slot.tex) {
            SDL_DestroyTexture(slot.tex);
            slot.tex = nullptr;
        }
        slot.tried = false;
    }
    ImGui_ImplSDLRenderer2_Shutdown();
    ImGui_ImplSDL2_Shutdown();
    ImGui::DestroyContext();
    g_hud_ready = false;
    g_hud_window = nullptr;
    g_hud_renderer = nullptr;
}

bool blueorb_nds_hud_is_open() {
    return g_hud_open;
}

int g_ctrl_subtab = 0;       // 0=Gamepad & Schematic, 1=Keyboard & Shortcuts
int g_glyph_style = 0;       // 0=Auto, 1=Xbox, 2=PS, 3=Switch, 4=Steam
int g_ctrl_profile = 0;      // 0=Default, 1=Nintendo (A/B right/bottom), 2=Xbox/PC
int g_hovered_action = -1;   // 0..11 hovered on left or right
int g_rebind_idx = -1;       // 0..11 into NdsButtonBindings
bool g_rebind_is_pad = false;
int* g_last_key_binds = nullptr;
int* g_last_pad_binds = nullptr;
bool* g_last_custom_pad = nullptr;

enum CtrlKind { CK_STEAM_DECK = 0, CK_STEAM_CTRL = 1, CK_PS = 2, CK_XBOX = 3, CK_SWITCH = 4, CK_GENERIC = 5 };

std::string to_lower_ascii(const char* s) {
    std::string out;
    if (!s) return out;
    for (; *s; ++s) out.push_back(static_cast<char>(std::tolower(static_cast<unsigned char>(*s))));
    return out;
}

CtrlKind detect_ctrl_kind(const char* name) {
    const std::string l = to_lower_ascii(name);
    if (l.find("steam deck") != std::string::npos || l.find("steamdeck") != std::string::npos || l.find("neptune") != std::string::npos)
        return CK_STEAM_DECK;
    if (l.find("steam controller") != std::string::npos || l.find("steamcontroller") != std::string::npos ||
        l.find("steam virtual") != std::string::npos || l.find("triton") != std::string::npos || l.find("ibex") != std::string::npos)
        return CK_STEAM_CTRL;
    if (l.find("dualsense") != std::string::npos || l.find("dual sense") != std::string::npos ||
        l.find("dualshock") != std::string::npos || l.find("dual shock") != std::string::npos ||
        l.find("playstation") != std::string::npos || l.find("sony") != std::string::npos ||
        l.find("ps4") != std::string::npos || l.find("ps5") != std::string::npos || l == "wireless controller")
        return CK_PS;
    if (l.find("xbox") != std::string::npos || l.find("x-box") != std::string::npos ||
        l.find("xinput") != std::string::npos || l.find("microsoft") != std::string::npos ||
        l.find("series x") != std::string::npos || l.find("360 controller") != std::string::npos)
        return CK_XBOX;
    if (l.find("pro controller") != std::string::npos || l.find("joy-con") != std::string::npos ||
        l.find("nintendo") != std::string::npos || l.find("switch") != std::string::npos)
        return CK_SWITCH;
    return CK_GENERIC;
}

const char* ctrl_kind_label(CtrlKind k) {
    switch (k) {
        case CK_STEAM_DECK: return "Steam Deck";
        case CK_STEAM_CTRL: return "Steam Controller";
        case CK_PS:         return "PlayStation DualSense";
        case CK_XBOX:       return "Xbox Controller";
        case CK_SWITCH:     return "Nintendo Switch Pro";
        default:            return "Generic Controller";
    }
}

const char* ctrl_kind_filename(CtrlKind k) {
    switch (k) {
        case CK_STEAM_DECK: return "steam_deck.png";
        case CK_STEAM_CTRL: return "steam_controller.png";
        case CK_PS:         return "playstation.png";
        case CK_XBOX:       return "xbox.png";
        case CK_SWITCH:     return "switch_pro.png";
        default:            return "generic.png";
    }
}

const CtrlTex& get_ctrl_tex(CtrlKind k) {
    CtrlTex& slot = g_ctrl_tex[static_cast<int>(k)];
    if (slot.tried || !g_hud_renderer) return slot;
    slot.tried = true;
    const char* fname = ctrl_kind_filename(k);
    std::string candidates[3];
    int ncand = 0;
    if (char* base = SDL_GetBasePath()) {
        candidates[ncand++] = std::string(base) + "controllers/" + fname;
        candidates[ncand++] = std::string(base) + "../Resources/ndsrecomp/controllers/" + fname;
        SDL_free(base);
    }
    candidates[ncand++] = std::string("tools/blueorb/src/controllers/") + fname;

    for (int i = 0; i < ncand; ++i) {
        int w = 0, h = 0, comp = 0;
        unsigned char* rgba = stbi_load(candidates[i].c_str(), &w, &h, &comp, 4);
        if (!rgba) continue;
        SDL_Texture* tex = SDL_CreateTexture(
            g_hud_renderer, SDL_PIXELFORMAT_ABGR8888, SDL_TEXTUREACCESS_STATIC, w, h);
        if (tex) {
            SDL_SetTextureBlendMode(tex, SDL_BLENDMODE_BLEND);
            SDL_UpdateTexture(tex, nullptr, rgba, w * 4);
            slot.tex = tex;
            slot.w = w;
            slot.h = h;
        }
        stbi_image_free(rgba);
        if (slot.tex) break;
    }
    return slot;
}

int resolve_glyph_style(CtrlKind k) {
    if (g_glyph_style != 0) return g_glyph_style;
    switch (k) {
        case CK_PS:         return 2; // PS
        case CK_SWITCH:     return 3; // Switch
        case CK_STEAM_DECK:
        case CK_STEAM_CTRL: return 4; // Steam
        default:            return 1; // Xbox
    }
}

const char* pad_button_label(int code, int style = 1) {
    if (code <= 0) return "Unbound";
    const int b = code - 1;
    if (style == 2) { // PlayStation
        switch (b) {
            case SDL_CONTROLLER_BUTTON_A: return "Cross";
            case SDL_CONTROLLER_BUTTON_B: return "Circle";
            case SDL_CONTROLLER_BUTTON_X: return "Square";
            case SDL_CONTROLLER_BUTTON_Y: return "Triangle";
            case SDL_CONTROLLER_BUTTON_LEFTSHOULDER: return "L1";
            case SDL_CONTROLLER_BUTTON_RIGHTSHOULDER: return "R1";
            case SDL_CONTROLLER_BUTTON_BACK: return "Share";
            case SDL_CONTROLLER_BUTTON_START: return "Options";
            case SDL_CONTROLLER_BUTTON_LEFTSTICK: return "L3";
            case SDL_CONTROLLER_BUTTON_RIGHTSTICK: return "R3";
            default: break;
        }
    } else if (style == 3) { // Switch
        switch (b) {
            case SDL_CONTROLLER_BUTTON_A: return "B";
            case SDL_CONTROLLER_BUTTON_B: return "A";
            case SDL_CONTROLLER_BUTTON_X: return "Y";
            case SDL_CONTROLLER_BUTTON_Y: return "X";
            case SDL_CONTROLLER_BUTTON_LEFTSHOULDER: return "L";
            case SDL_CONTROLLER_BUTTON_RIGHTSHOULDER: return "R";
            case SDL_CONTROLLER_BUTTON_BACK: return "Minus";
            case SDL_CONTROLLER_BUTTON_START: return "Plus";
            default: break;
        }
    } else if (style == 4) { // Steam
        switch (b) {
            case SDL_CONTROLLER_BUTTON_A: return "A";
            case SDL_CONTROLLER_BUTTON_B: return "B";
            case SDL_CONTROLLER_BUTTON_X: return "X";
            case SDL_CONTROLLER_BUTTON_Y: return "Y";
            case SDL_CONTROLLER_BUTTON_LEFTSHOULDER: return "LB";
            case SDL_CONTROLLER_BUTTON_RIGHTSHOULDER: return "RB";
            case SDL_CONTROLLER_BUTTON_BACK: return "View";
            case SDL_CONTROLLER_BUTTON_START: return "Menu";
            default: break;
        }
    }
    switch (b) {
        case SDL_CONTROLLER_BUTTON_A: return "A";
        case SDL_CONTROLLER_BUTTON_B: return "B";
        case SDL_CONTROLLER_BUTTON_X: return "X";
        case SDL_CONTROLLER_BUTTON_Y: return "Y";
        case SDL_CONTROLLER_BUTTON_BACK: return "Back";
        case SDL_CONTROLLER_BUTTON_GUIDE: return "Home";
        case SDL_CONTROLLER_BUTTON_START: return "Start";
        case SDL_CONTROLLER_BUTTON_LEFTSTICK: return "L3";
        case SDL_CONTROLLER_BUTTON_RIGHTSTICK: return "R3";
        case SDL_CONTROLLER_BUTTON_LEFTSHOULDER: return "LB";
        case SDL_CONTROLLER_BUTTON_RIGHTSHOULDER: return "RB";
        case SDL_CONTROLLER_BUTTON_DPAD_UP: return "D-Up";
        case SDL_CONTROLLER_BUTTON_DPAD_DOWN: return "D-Down";
        case SDL_CONTROLLER_BUTTON_DPAD_LEFT: return "D-Left";
        case SDL_CONTROLLER_BUTTON_DPAD_RIGHT: return "D-Right";
        default: return "Btn";
    }
}

bool blueorb_nds_hud_process_event(const SDL_Event& event) {
    if (!g_hud_ready) return false;
    ImGui_ImplSDL2_ProcessEvent(&event);

    // Live button/key capture when waiting for a rebind
    if (g_hud_open && g_rebind_idx >= 0 && g_rebind_idx < 12) {
        if (event.type == SDL_KEYDOWN && !event.key.repeat) {
            const SDL_Scancode sc = event.key.keysym.scancode;
            if (sc == SDL_SCANCODE_ESCAPE) {
                g_rebind_idx = -1;
                return true;
            }
            if (!g_rebind_is_pad && g_last_key_binds) {
                g_last_key_binds[g_rebind_idx] = static_cast<int>(sc);
                g_rebind_idx = -1;
                g_settings_dirty = true;
                return true;
            }
        }
        if (event.type == SDL_CONTROLLERBUTTONDOWN && g_rebind_is_pad && g_last_pad_binds) {
            const int btn = static_cast<int>(event.cbutton.button);
            if (btn != SDL_CONTROLLER_BUTTON_GUIDE) {
                g_last_pad_binds[g_rebind_idx] = btn + 1;
                if (g_last_custom_pad) *g_last_custom_pad = true;
                g_rebind_idx = -1;
                g_settings_dirty = true;
                return true;
            }
        }
        return true;
    }

    if (event.type == SDL_KEYDOWN && !event.key.repeat &&
        event.key.keysym.scancode == SDL_SCANCODE_ESCAPE) {
        g_hud_open = !g_hud_open;
        g_rebind_idx = -1;
        return true;
    }
    if (event.type == SDL_CONTROLLERBUTTONDOWN &&
        event.cbutton.button == SDL_CONTROLLER_BUTTON_GUIDE) {
        g_hud_open = !g_hud_open;
        g_rebind_idx = -1;
        return true;
    }
    if (g_hud_open) {
        if (event.type == SDL_QUIT ||
            (event.type == SDL_WINDOWEVENT &&
             event.window.event == SDL_WINDOWEVENT_CLOSE)) {
            return false;
        }
        return true;
    }
    return false;
}

void save_hud_settings(const BlueOrbNdsHudOptions& opts) {
    FILE* f = std::fopen("blueorb_nds_settings.ini", "wb");
    if (!f) return;
    if (opts.screen_layout) std::fprintf(f, "screen_layout=%d\n", *opts.screen_layout);
    if (opts.swap_screens) std::fprintf(f, "swap_screens=%d\n", *opts.swap_screens ? 1 : 0);
    if (opts.fullscreen) std::fprintf(f, "fullscreen=%d\n", *opts.fullscreen ? 1 : 0);
    if (opts.window_scale) std::fprintf(f, "window_scale=%d\n", *opts.window_scale);
    if (opts.screen_gap) std::fprintf(f, "screen_gap=%d\n", *opts.screen_gap ? 1 : 0);
    if (opts.screen_gap_size) std::fprintf(f, "screen_gap_size=%d\n", *opts.screen_gap_size);
    if (opts.tab_turbo) std::fprintf(f, "tab_turbo=%d\n", *opts.tab_turbo ? 1 : 0);
    std::fprintf(f, "show_fps=%d\n", g_show_fps ? 1 : 0);
    if (opts.internal_resolution) std::fprintf(f, "internal_resolution=%d\n", *opts.internal_resolution);
    if (opts.texture_upscale) std::fprintf(f, "texture_upscale=%d\n", *opts.texture_upscale);
    if (opts.antialiasing) std::fprintf(f, "antialiasing=%d\n", *opts.antialiasing);
    if (opts.frame_interpolation) std::fprintf(f, "frame_interpolation=%d\n", *opts.frame_interpolation ? 1 : 0);
    if (opts.audio_mute) std::fprintf(f, "audio_mute=%d\n", *opts.audio_mute ? 1 : 0);
    if (opts.audio_volume) std::fprintf(f, "audio_volume=%.3f\n", *opts.audio_volume);
    std::fprintf(f, "glyph_style=%d\n", g_glyph_style);
    std::fprintf(f, "ctrl_profile=%d\n", g_ctrl_profile);
    if (opts.custom_gamepad_bindings) std::fprintf(f, "custom_gamepad=%d\n", *opts.custom_gamepad_bindings ? 1 : 0);
    if (opts.keyboard_bindings) {
        std::fprintf(f, "keys=");
        for (int i = 0; i < 12; ++i) std::fprintf(f, "%s%d", i ? "," : "", opts.keyboard_bindings[i]);
        std::fprintf(f, "\n");
    }
    if (opts.gamepad_bindings) {
        std::fprintf(f, "pad=");
        for (int i = 0; i < 12; ++i) std::fprintf(f, "%s%d", i ? "," : "", opts.gamepad_bindings[i]);
        std::fprintf(f, "\n");
    }
    std::fclose(f);
}

void load_hud_settings_once(const BlueOrbNdsHudOptions& opts) {
    if (g_settings_loaded) return;
    g_settings_loaded = true;
    FILE* f = std::fopen("blueorb_nds_settings.ini", "rb");
    if (!f) return;
    bool apply_disp = false, apply_fs = false, apply_scale = false, apply_audio = false;
    char line[256];
    while (std::fgets(line, sizeof(line), f)) {
        char* eq = std::strchr(line, '=');
        if (!eq) continue;
        *eq = '\0';
        const char* k = line;
        const char* v = eq + 1;
        if (std::strcmp(k, "screen_layout") == 0 && opts.screen_layout) {
            *opts.screen_layout = std::clamp(std::atoi(v), 0, 5); apply_disp = true;
        } else if (std::strcmp(k, "swap_screens") == 0 && opts.swap_screens) {
            *opts.swap_screens = (std::atoi(v) != 0); apply_disp = true;
        } else if (std::strcmp(k, "fullscreen") == 0 && opts.fullscreen) {
            *opts.fullscreen = (std::atoi(v) != 0); apply_fs = true;
        } else if (std::strcmp(k, "window_scale") == 0 && opts.window_scale) {
            *opts.window_scale = std::clamp(std::atoi(v), 1, 5); apply_scale = true;
        } else if (std::strcmp(k, "screen_gap") == 0 && opts.screen_gap) {
            *opts.screen_gap = (std::atoi(v) != 0); apply_disp = true;
        } else if (std::strcmp(k, "screen_gap_size") == 0 && opts.screen_gap_size) {
            *opts.screen_gap_size = std::clamp(std::atoi(v), 0, 192); apply_disp = true;
        } else if (std::strcmp(k, "tab_turbo") == 0 && opts.tab_turbo) {
            *opts.tab_turbo = (std::atoi(v) != 0);
        } else if (std::strcmp(k, "show_fps") == 0) {
            g_show_fps = (std::atoi(v) != 0);
        } else if (std::strcmp(k, "internal_resolution") == 0 && opts.internal_resolution) {
            *opts.internal_resolution = std::clamp(std::atoi(v), 1, 6); apply_disp = true;
        } else if (std::strcmp(k, "texture_upscale") == 0 && opts.texture_upscale) {
            *opts.texture_upscale = std::clamp(std::atoi(v), 1, 4); apply_disp = true;
        } else if (std::strcmp(k, "antialiasing") == 0 && opts.antialiasing) {
            *opts.antialiasing = std::clamp(std::atoi(v), 0, 8); apply_disp = true;
        } else if (std::strcmp(k, "frame_interpolation") == 0 && opts.frame_interpolation) {
            *opts.frame_interpolation = (std::atoi(v) != 0); apply_disp = true;
        } else if (std::strcmp(k, "audio_mute") == 0 && opts.audio_mute) {
            *opts.audio_mute = (std::atoi(v) != 0); apply_audio = true;
        } else if (std::strcmp(k, "audio_volume") == 0 && opts.audio_volume) {
            *opts.audio_volume = std::clamp(static_cast<float>(std::atof(v)), 0.0f, 1.0f); apply_audio = true;
        } else if (std::strcmp(k, "glyph_style") == 0) {
            g_glyph_style = std::clamp(std::atoi(v), 0, 4);
        } else if (std::strcmp(k, "ctrl_profile") == 0) {
            g_ctrl_profile = std::clamp(std::atoi(v), 0, 2);
        } else if (std::strcmp(k, "custom_gamepad") == 0 && opts.custom_gamepad_bindings) {
            *opts.custom_gamepad_bindings = (std::atoi(v) != 0);
        } else if (std::strcmp(k, "keys") == 0 && opts.keyboard_bindings) {
            const char* p = v;
            for (int i = 0; i < 12 && *p; ++i) {
                opts.keyboard_bindings[i] = std::atoi(p);
                p = std::strchr(p, ',');
                if (!p) break;
                ++p;
            }
        } else if (std::strcmp(k, "pad") == 0 && opts.gamepad_bindings) {
            const char* p = v;
            for (int i = 0; i < 12 && *p; ++i) {
                opts.gamepad_bindings[i] = std::atoi(p);
                p = std::strchr(p, ',');
                if (!p) break;
                ++p;
            }
        }
    }
    std::fclose(f);
    if (apply_disp && opts.request_apply_display) *opts.request_apply_display = true;
    if (apply_fs && opts.request_apply_fullscreen) *opts.request_apply_fullscreen = true;
    if (apply_scale && opts.request_apply_scale) *opts.request_apply_scale = true;
    if (apply_audio && opts.request_apply_audio) *opts.request_apply_audio = true;
}

void blueorb_nds_hud_render(SDL_Renderer* renderer,
                            unsigned window_index,
                            const BlueOrbNdsHudOptions& opts) {
    if (!g_hud_ready || window_index != 0 || renderer != g_hud_renderer) return;
    load_hud_settings_once(opts);

    ++g_fps_frames;
    const auto now = std::chrono::steady_clock::now();
    const double dt = std::chrono::duration<double>(now - g_fps_last).count();
    if (dt >= 0.5) {
        g_fps_value = g_fps_frames / dt;
        g_fps_frames = 0;
        g_fps_last = now;
    }

    const bool ff_now = opts.fast_forward_active && *opts.fast_forward_active;
    if (ff_now != g_last_ff_state) {
        g_last_ff_state = ff_now;
        g_ff_toast_on = ff_now;
        g_ff_toast_until = now + std::chrono::milliseconds(1600);
    }
    const bool show_toast = (now < g_ff_toast_until);

    if (!g_hud_open && !g_show_fps && !ff_now && !show_toast) return;

    int win_w = 0, win_h = 0;
    SDL_GetWindowSize(g_hud_window, &win_w, &win_h);
    if (win_w <= 0 || win_h <= 0) return;

    ImGui_ImplSDLRenderer2_NewFrame();
    ImGui_ImplSDL2_NewFrame();
    ImGui::NewFrame();

    // Top-left FPS / Fast Forward pill (matches 3DS / GBA / GB HUD)
    if ((g_show_fps || ff_now) && !g_hud_open) {
        ImGui::SetNextWindowPos(ImVec2(12.0f, 12.0f), ImGuiCond_Always);
        ImGui::SetNextWindowBgAlpha(0.80f);
        ImGui::Begin("##blueorb_nds_fps", nullptr,
                     ImGuiWindowFlags_NoDecoration |
                         ImGuiWindowFlags_AlwaysAutoResize |
                         ImGuiWindowFlags_NoFocusOnAppearing |
                         ImGuiWindowFlags_NoNav |
                         ImGuiWindowFlags_NoInputs);
        if (g_show_fps) {
            ImGui::TextColored(ImVec4(0.32f, 0.88f, 0.54f, 1.0f), "%.1f FPS", g_fps_value);
        }
        if (ff_now) {
            if (g_show_fps) ImGui::SameLine();
            ImGui::TextColored(ImVec4(1.0f, 0.76f, 0.24f, 1.0f), ">> SPEED UP");
        }
        ImGui::End();
    }

    // Top-center toast notification when toggling Fast Forward (matches 3DS toast)
    if (show_toast && !g_hud_open) {
        ImGui::SetNextWindowPos(ImVec2(win_w * 0.5f, 18.0f), ImGuiCond_Always, ImVec2(0.5f, 0.0f));
        ImGui::SetNextWindowBgAlpha(0.86f);
        ImGui::Begin("##blueorb_nds_toast", nullptr,
                     ImGuiWindowFlags_NoDecoration |
                         ImGuiWindowFlags_AlwaysAutoResize |
                         ImGuiWindowFlags_NoFocusOnAppearing |
                         ImGuiWindowFlags_NoNav |
                         ImGuiWindowFlags_NoInputs);
        if (g_ff_toast_on) {
            ImGui::TextColored(ImVec4(1.0f, 0.76f, 0.24f, 1.0f), "Fast Forward: ON");
        } else {
            ImGui::TextColored(kTextSecondary, "Fast Forward: OFF");
        }
        ImGui::End();
    }

    if (g_hud_open) {
        // Dark translucent backdrop scrim (identical to 3DS menus.rs)
        ImDrawList* bg = ImGui::GetBackgroundDrawList();
        bg->AddRectFilled(ImVec2(0.0f, 0.0f),
                          ImVec2((float)win_w, (float)win_h),
                          IM_COL32(6, 9, 16, 184));

        const float modal_w = std::clamp((float)win_w * 0.84f, 340.0f, std::max(340.0f, (float)win_w - 32.0f));
        const float modal_h = std::clamp((float)win_h * 0.86f, 320.0f, std::max(320.0f, (float)win_h - 32.0f));
        ImGui::SetNextWindowPos(ImVec2(win_w * 0.5f, win_h * 0.5f),
                                ImGuiCond_Always, ImVec2(0.5f, 0.5f));
        ImGui::SetNextWindowSize(ImVec2(modal_w, modal_h), ImGuiCond_Always);

        ImGui::Begin("##blueorb_nds_menu", nullptr,
                     ImGuiWindowFlags_NoTitleBar |
                         ImGuiWindowFlags_NoResize |
                         ImGuiWindowFlags_NoMove |
                         ImGuiWindowFlags_NoCollapse);

        // Header row (matches 3DS pause modal header)
        ImGui::TextColored(kTextPrimary, "%s", g_game_title.c_str());
        ImGui::SameLine();
        ImGui::TextColored(kAccentCyan, "  ·  Nintendo DS");
        ImGui::SameLine(std::max(0.0f, ImGui::GetContentRegionAvail().x + ImGui::GetCursorPosX() - 96.0f));
        if (draw_primary_button("Resume", 96.0f, 26.0f)) {
            g_hud_open = false;
        }
        ImGui::Spacing();

        // 6-tab segmented pill bar (EXACT same 6 tabs as 3DS menus.rs!)
        const float avail = ImGui::GetContentRegionAvail().x;
        const float tab_w = (avail - 5.0f * 5.0f) / 6.0f;
        const char* tab_names[6] = {"Game", "Video", "Audio", "Controllers", "Cheats", "General"};
        ImGui::PushStyleVar(ImGuiStyleVar_ItemSpacing, ImVec2(5.0f, 6.0f));
        for (int i = 0; i < 6; ++i) {
            if (i > 0) ImGui::SameLine();
            if (draw_pill_button(tab_names[i], g_active_tab == i, tab_w, 30.0f)) {
                g_active_tab = i;
            }
        }
        ImGui::PopStyleVar();
        ImGui::Spacing();

        const float body_h = ImGui::GetContentRegionAvail().y - 34.0f;
        ImGui::BeginChild("##blueorb_nds_body", ImVec2(-1.0f, std::max(140.0f, body_h)), false);

        const int cur_layout = opts.screen_layout ? *opts.screen_layout : 0;
        const char* layout_lbl = cur_layout == 0 ? "Large Top"
                               : cur_layout == 1 ? "Stacked"
                               : cur_layout == 2 ? "Side by Side"
                               : cur_layout == 3 ? "Separate Windows"
                               : cur_layout == 4 ? "Top Only"
                                                 : "Bottom Only";

        if (g_active_tab == 0) {
            // ======================== GAME TAB (3DS parity) ========================
            begin_frosted_card("##card_session", 96.0f);
            std::string badge = std::string("4:3 Native  |  ") + layout_lbl;
            draw_section_title("Session", badge.c_str());
            const float bw = (ImGui::GetContentRegionAvail().x - 24.0f) / 4.0f;
            if (draw_primary_button("Resume (Esc)", bw, 34.0f)) {
                g_hud_open = false;
            }
            ImGui::SameLine();
            if (ImGui::Button("Fullscreen", ImVec2(bw, 34.0f))) {
                if (opts.fullscreen) *opts.fullscreen = !(*opts.fullscreen);
                if (opts.request_apply_fullscreen) *opts.request_apply_fullscreen = true;
            }
            ImGui::SameLine();
            if (ImGui::Button("Launcher", ImVec2(bw, 34.0f))) {
                relaunch_blueorb_launcher();
                if (opts.running) *opts.running = false;
                g_hud_open = false;
            }
            ImGui::SameLine();
            if (draw_danger_button("Quit Game", bw, 34.0f)) {
                if (opts.running) *opts.running = false;
                g_hud_open = false;
            }
            end_frosted_card();
            ImGui::Spacing();

            begin_frosted_card("##card_quick", 142.0f);
            draw_section_title("Quick Settings", nullptr);
            draw_apple_toggle_row("q_fps", "Show FPS HUD", "Displays live frame rate in the top-left corner.", &g_show_fps);
            if (opts.tab_turbo) {
                draw_apple_toggle_row("q_ff", "Fast Forward (Tab Toggle)", "Press Tab to toggle speed up ON/OFF.", opts.tab_turbo);
            }
            if (opts.screen_gap && draw_apple_toggle_row("q_gap", "Gap Between DS Screens", "Adds hinge space in Stacked layout.", opts.screen_gap)) {
                if (opts.request_apply_display) *opts.request_apply_display = true;
            }
            end_frosted_card();
            ImGui::Spacing();

            begin_frosted_card("##card_saves", 92.0f);
            draw_section_title("Save Data & Pokémon Bank", "512 KB Flash");
            ImGui::TextWrapped("Saves persist automatically to user/nds_saves/<TITLE_ID>/ (.sav). Compatible with BlueOrb Pokémon Bank (Gen 4 & Gen 5 — WIP).");
            end_frosted_card();
        } else if (g_active_tab == 1) {
            // ======================== VIDEO TAB (3DS parity) ========================
            begin_frosted_card("##card_layout", 364.0f);
            draw_section_title("Screen Layout (3DS Parity)", layout_lbl);
            const float half_w = (ImGui::GetContentRegionAvail().x - 10.0f) * 0.5f;
            if (draw_layout_card("lay_largetop", "Large Top", "Big top + small bottom", 0, cur_layout == 0, half_w)) {
                if (opts.screen_layout) *opts.screen_layout = 0;
                if (opts.request_apply_display) *opts.request_apply_display = true;
            }
            ImGui::SameLine();
            if (draw_layout_card("lay_stack", "Stacked", "Top above bottom", 1, cur_layout == 1, half_w)) {
                if (opts.screen_layout) *opts.screen_layout = 1;
                if (opts.request_apply_display) *opts.request_apply_display = true;
            }
            if (draw_layout_card("lay_sbs", "Side by Side", "Equal screens side by side", 2, cur_layout == 2, half_w)) {
                if (opts.screen_layout) *opts.screen_layout = 2;
                if (opts.request_apply_display) *opts.request_apply_display = true;
            }
            ImGui::SameLine();
            if (draw_layout_card("lay_sep", "Separate Windows", "Detach bottom screen live", 3, cur_layout == 3, half_w)) {
                if (opts.screen_layout) *opts.screen_layout = 3;
                if (opts.request_apply_display) *opts.request_apply_display = true;
            }
            if (draw_layout_card("lay_top", "Top Only", "Single top screen", 4, cur_layout == 4, half_w)) {
                if (opts.screen_layout) *opts.screen_layout = 4;
                if (opts.request_apply_display) *opts.request_apply_display = true;
            }
            ImGui::SameLine();
            if (draw_layout_card("lay_bot", "Bottom Only", "Single touch screen", 5, cur_layout == 5, half_w)) {
                if (opts.screen_layout) *opts.screen_layout = 5;
                if (opts.request_apply_display) *opts.request_apply_display = true;
            }
            ImGui::Spacing();
            if (opts.swap_screens && draw_apple_toggle_row("v_swap", "Swap Screens", "Invert Top and Bottom screen positions.", opts.swap_screens)) {
                if (opts.request_apply_display) *opts.request_apply_display = true;
            }
            if (opts.fullscreen && draw_apple_toggle_row("v_fs", "Fullscreen", "Borderless fullscreen on main display.", opts.fullscreen)) {
                if (opts.request_apply_fullscreen) *opts.request_apply_fullscreen = true;
            }
            ImGui::Spacing();

            ImGui::TextColored(kTextSecondary, "Window Scale");
            const float sw = (ImGui::GetContentRegionAvail().x - 20.0f) / 5.0f;
            const int cur_sc = opts.window_scale ? *opts.window_scale : 3;
            const char* sc_lbls[5] = {"1x", "2x", "3x", "4x", "5x"};
            for (int i = 0; i < 5; ++i) {
                if (i > 0) ImGui::SameLine();
                if (draw_pill_button(sc_lbls[i], cur_sc == (i + 1), sw, 26.0f)) {
                    if (opts.window_scale) *opts.window_scale = i + 1;
                    if (opts.request_apply_scale) *opts.request_apply_scale = true;
                }
            }
            end_frosted_card();
            ImGui::Spacing();

            begin_frosted_card("##card_3d", 340.0f);
            draw_section_title("3D Rendering & Performance", nullptr);

            ImGui::TextColored(kTextSecondary, "Internal 3D Resolution (applies on restart)");
            const int res_vals[5] = {1, 2, 3, 4, 6};
            const char* res_lbls[5] = {"1x (192p)", "2x", "3x", "4x", "6x"};
            const int cur_res = opts.internal_resolution ? *opts.internal_resolution : 1;
            const float rw = (ImGui::GetContentRegionAvail().x - 20.0f) / 5.0f;
            for (int i = 0; i < 5; ++i) {
                if (i > 0) ImGui::SameLine();
                if (draw_pill_button(res_lbls[i], cur_res == res_vals[i], rw, 26.0f)) {
                    if (opts.internal_resolution) *opts.internal_resolution = res_vals[i];
                    if (opts.request_apply_display) *opts.request_apply_display = true;
                }
            }
            ImGui::Spacing();

            ImGui::TextColored(kTextSecondary, "Texture Upscale");
            const int tex_vals[3] = {1, 2, 4};
            const char* tex_lbls[3] = {"1x Native", "2x Upscale", "4x Upscale"};
            const int cur_tex = opts.texture_upscale ? *opts.texture_upscale : 1;
            const float tw = (ImGui::GetContentRegionAvail().x - 10.0f) / 3.0f;
            for (int i = 0; i < 3; ++i) {
                if (i > 0) ImGui::SameLine();
                if (draw_pill_button(tex_lbls[i], cur_tex == tex_vals[i], tw, 26.0f)) {
                    if (opts.texture_upscale) *opts.texture_upscale = tex_vals[i];
                    if (opts.request_apply_display) *opts.request_apply_display = true;
                }
            }
            ImGui::Spacing();

            if (opts.frame_interpolation && draw_apple_toggle_row("v_interp", "Frame Interpolation (60 Hz)", "Smooths motion between frames.", opts.frame_interpolation)) {
                if (opts.request_apply_display) *opts.request_apply_display = true;
            }
            if (opts.screen_gap && draw_apple_toggle_row("v_gap", "Gap Between Screens", "Hinge spacing in Stacked mode.", opts.screen_gap)) {
                if (opts.request_apply_display) *opts.request_apply_display = true;
            }
            if (opts.screen_gap && *opts.screen_gap && opts.screen_gap_size) {
                if (ImGui::SliderInt("Gap Size (px)", opts.screen_gap_size, 0, 192)) {
                    if (opts.request_apply_display) *opts.request_apply_display = true;
                }
            }
            if (opts.tab_turbo) {
                draw_apple_toggle_row("v_ff", "Fast Forward (Tab Toggle)", "Press Tab to toggle speed up ON/OFF.", opts.tab_turbo);
            }
            draw_apple_toggle_row("v_fps", "Show FPS HUD", "Shows live FPS counter in top-left.", &g_show_fps);
            end_frosted_card();
        } else if (g_active_tab == 2) {
            // ======================== AUDIO TAB (3DS parity) ========================
            begin_frosted_card("##card_audio", 148.0f);
            float vol_pct = opts.audio_volume ? (*opts.audio_volume * 100.0f) : 100.0f;
            char vbuf[32];
            std::snprintf(vbuf, sizeof(vbuf), "%.0f%%", vol_pct);
            draw_section_title("Audio Output", vbuf);
            ImGui::TextColored(kTextSecondary, "Controls live Nintendo DS 16-channel SPU audio.");
            ImGui::Spacing();
            if (opts.audio_volume) {
                ImGui::SetNextItemWidth(-1.0f);
                if (ImGui::SliderFloat("##vol", opts.audio_volume, 0.0f, 1.0f, "Master Volume: %.0f%%")) {
                    if (opts.request_apply_audio) *opts.request_apply_audio = true;
                }
            }
            ImGui::Spacing();
            if (opts.audio_mute && draw_apple_toggle_row("a_mute", "Mute Audio", "Silences all game sound immediately.", opts.audio_mute)) {
                if (opts.request_apply_audio) *opts.request_apply_audio = true;
            }
            end_frosted_card();
        } else if (g_active_tab == 3) {
            // ======================== CONTROLLERS TAB (3DS parity) ========================
            g_last_key_binds = opts.keyboard_bindings;
            g_last_pad_binds = opts.gamepad_bindings;
            g_last_custom_pad = opts.custom_gamepad_bindings;

            const bool has_pad = opts.controller_name && opts.controller_name[0];
            const CtrlKind active_kind = has_pad ? detect_ctrl_kind(opts.controller_name) : CK_GENERIC;
            const int resolved_style = resolve_glyph_style(active_kind);

            // Connected Device Strip (exact 3DS parity)
            begin_frosted_card("##card_ctrl_dev", 72.0f);
            draw_section_title("Active Input Device",
                has_pad ? opts.controller_name : "Auto (Generic Fallback)");
            if (has_pad) {
                ImGui::TextColored(kAccentCyan, "P1  ·  %s  (%s)", opts.controller_name, ctrl_kind_label(active_kind));
            } else {
                ImGui::TextColored(kTextSecondary, "No gamepad connected — showing Generic Controller schematic (Keyboard active).");
            }
            end_frosted_card();
            ImGui::Spacing();

            // Sub-tab bar matching 3DS controller_ui.rs
            const float sub_w = (ImGui::GetContentRegionAvail().x - 8.0f) * 0.5f;
            if (draw_pill_button("Gamepad & Schematic", g_ctrl_subtab == 0, sub_w, 28.0f)) {
                g_ctrl_subtab = 0;
                g_rebind_idx = -1;
            }
            ImGui::SameLine();
            if (draw_pill_button("Keyboard & Shortcuts", g_ctrl_subtab == 1, sub_w, 28.0f)) {
                g_ctrl_subtab = 1;
                g_rebind_idx = -1;
            }
            ImGui::Spacing();

            if (g_ctrl_subtab == 0) {
                const float total_w = ImGui::GetContentRegionAvail().x;
                const bool side_by_side = (total_w >= 620.0f);
                const float left_w = side_by_side ? std::floor(total_w * 0.40f) : total_w;
                const float right_w = side_by_side ? (total_w - left_w - 10.0f) : total_w;

                auto draw_left_settings = [&]() {
                    ImGui::PushStyleVar(ImGuiStyleVar_WindowPadding, ImVec2(12.0f, 10.0f));
                    ImGui::BeginChild("##card_ctrl_left", ImVec2(left_w, 360.0f), true);
                    draw_section_title("Controller Settings", nullptr);
                    if (ImGui::Button("Reset Defaults", ImVec2(-1.0f, 24.0f))) {
                        g_rebind_idx = -1;
                        g_glyph_style = 0;
                        g_ctrl_profile = 0;
                        if (opts.request_reset_pad) *opts.request_reset_pad = true;
                    }
                    ImGui::Spacing();

                    ImGui::TextColored(kTextSecondary, "Button Glyph Style");
                    const char* gnames[5] = {"Auto", "Xbox", "PS", "Switch", "Steam"};
                    const float gw = (ImGui::GetContentRegionAvail().x - 16.0f) / 5.0f;
                    for (int i = 0; i < 5; ++i) {
                        if (i > 0) ImGui::SameLine(0.0f, 4.0f);
                        if (draw_pill_button(gnames[i], g_glyph_style == i, gw, 24.0f)) {
                            g_glyph_style = i;
                        }
                    }
                    ImGui::Spacing();

                    ImGui::TextColored(kTextSecondary, "Profile");
                    const char* pnames[3] = {"Default", "Nintendo", "Xbox/PC"};
                    const float pw = (ImGui::GetContentRegionAvail().x - 8.0f) / 3.0f;
                    for (int i = 0; i < 3; ++i) {
                        if (i > 0) ImGui::SameLine(0.0f, 4.0f);
                        if (draw_pill_button(pnames[i], g_ctrl_profile == i, pw, 24.0f)) {
                            g_ctrl_profile = i;
                            g_rebind_idx = -1;
                            if (opts.gamepad_bindings) {
                                if (i == 1) { // Nintendo layout (A=East, B=South, X=North, Y=West)
                                    opts.gamepad_bindings[4] = SDL_CONTROLLER_BUTTON_B + 1;
                                    opts.gamepad_bindings[5] = SDL_CONTROLLER_BUTTON_A + 1;
                                    opts.gamepad_bindings[6] = SDL_CONTROLLER_BUTTON_Y + 1;
                                    opts.gamepad_bindings[7] = SDL_CONTROLLER_BUTTON_X + 1;
                                    if (opts.custom_gamepad_bindings) *opts.custom_gamepad_bindings = true;
                                } else if (i == 2) { // Xbox/PC (A=South, B=East, X=West, Y=North)
                                    opts.gamepad_bindings[4] = SDL_CONTROLLER_BUTTON_A + 1;
                                    opts.gamepad_bindings[5] = SDL_CONTROLLER_BUTTON_B + 1;
                                    opts.gamepad_bindings[6] = SDL_CONTROLLER_BUTTON_X + 1;
                                    opts.gamepad_bindings[7] = SDL_CONTROLLER_BUTTON_Y + 1;
                                    if (opts.custom_gamepad_bindings) *opts.custom_gamepad_bindings = true;
                                } else if (opts.request_reset_pad) {
                                    *opts.request_reset_pad = true;
                                }
                            }
                        }
                    }
                    ImGui::Spacing();
                    ImGui::Separator();
                    ImGui::Spacing();
                    ImGui::TextColored(kTextPrimary, "Button Mapping");
                    ImGui::Spacing();

                    struct BindRow { const char* name; int idx; };
                    const BindRow order[12] = {
                        {"A (Confirm)", 4}, {"B (Cancel)", 5},
                        {"X", 6}, {"Y", 7},
                        {"L Shoulder", 8}, {"R Shoulder", 9},
                        {"Start", 10}, {"Select", 11},
                        {"D-Pad Up", 0}, {"D-Pad Down", 1},
                        {"D-Pad Left", 2}, {"D-Pad Right", 3},
                    };
                    g_hovered_action = -1;
                    for (int r = 0; r < 12; ++r) {
                        const int idx = order[r].idx;
                        const bool waiting = (g_rebind_idx == idx && g_rebind_is_pad);
                        std::string val_str = waiting ? "Press button..."
                                            : (opts.gamepad_bindings ? pad_button_label(opts.gamepad_bindings[idx], resolved_style) : "—");
                        char lbl[96];
                        std::snprintf(lbl, sizeof(lbl), "%s   ·   %s##lbind_%d", order[r].name, val_str.c_str(), idx);
                        if (waiting) {
                            ImGui::PushStyleColor(ImGuiCol_Button, ImVec4(0.86f, 0.58f, 0.14f, 0.92f));
                            ImGui::PushStyleColor(ImGuiCol_ButtonHovered, ImVec4(0.92f, 0.64f, 0.18f, 0.98f));
                        }
                        if (ImGui::Button(lbl, ImVec2(-1.0f, 25.0f))) {
                            g_rebind_idx = waiting ? -1 : idx;
                            g_rebind_is_pad = true;
                        }
                        if (ImGui::IsItemHovered()) g_hovered_action = idx;
                        if (waiting) ImGui::PopStyleColor(2);
                    }
                    ImGui::EndChild();
                    ImGui::PopStyleVar();
                };

                auto draw_right_schematic = [&]() {
                    ImGui::PushStyleVar(ImGuiStyleVar_WindowPadding, ImVec2(12.0f, 10.0f));
                    ImGui::BeginChild("##card_ctrl_right", ImVec2(right_w, 360.0f), true, ImGuiWindowFlags_NoScrollbar);
                    draw_section_title(ctrl_kind_label(active_kind), has_pad ? "Auto-Detected" : "Generic Fallback");
                    ImGui::TextColored(kTextSecondary, "Click any callout label or row on the left to remap.");
                    ImGui::Spacing();

                    const ImVec2 well_p0 = ImGui::GetCursorScreenPos();
                    const float well_w = ImGui::GetContentRegionAvail().x;
                    const float well_h = std::max(240.0f, ImGui::GetContentRegionAvail().y - 4.0f);
                    const ImVec2 well_p1(well_p0.x + well_w, well_p0.y + well_h);
                    ImDrawList* dl = ImGui::GetWindowDrawList();

                    // PokéNav / DexNav blueprint grid (exact 3DS aesthetic!)
                    dl->AddRectFilled(well_p0, well_p1, IM_COL32(10, 14, 24, 245), 8.0f);
                    for (float gx = well_p0.x + 24.0f; gx < well_p1.x; gx += 24.0f) {
                        dl->AddLine(ImVec2(gx, well_p0.y + 1), ImVec2(gx, well_p1.y - 1), IM_COL32(42, 62, 98, 42));
                    }
                    for (float gy = well_p0.y + 24.0f; gy < well_p1.y; gy += 24.0f) {
                        dl->AddLine(ImVec2(well_p0.x + 1, gy), ImVec2(well_p1.x - 1, gy), IM_COL32(42, 62, 98, 42));
                    }
                    dl->AddRect(well_p0, well_p1, IM_COL32(255, 255, 255, 26), 8.0f, 0, 1.2f);

                    const float col_w = std::clamp(well_w * 0.25f, 88.0f, 114.0f);
                    const float inner_w = std::max(96.0f, well_w - 2.0f * col_w - 20.0f);
                    const float inner_h = std::max(96.0f, well_h - 32.0f);
                    const CtrlTex& ctex = get_ctrl_tex(active_kind);
                    const float aspect = (ctex.tex && ctex.h > 0) ? (float(ctex.w) / float(ctex.h)) : 1.5f;
                    float draw_w = inner_w, draw_h = inner_w / aspect;
                    if (draw_h > inner_h) { draw_h = inner_h; draw_w = inner_h * aspect; }
                    const float cx = well_p0.x + well_w * 0.5f;
                    const float cy = well_p0.y + well_h * 0.5f;
                    const ImVec2 img_p0(cx - draw_w * 0.5f, cy - draw_h * 0.5f);
                    const ImVec2 img_p1(cx + draw_w * 0.5f, cy + draw_h * 0.5f);
                    if (ctex.tex) {
                        dl->AddImage((ImTextureID)ctex.tex, img_p0, img_p1);
                    }

                    auto uv = [&](float u, float v) -> ImVec2 {
                        return ImVec2(img_p0.x + draw_w * u, img_p0.y + draw_h * v);
                    };

                    // Exact calibrated (u, v) anchor coordinates from 3DS controller_ui.rs!
                    ImVec2 a_l, a_dpad, a_sel, a_r, a_x, a_a, a_b, a_y, a_start;
                    switch (active_kind) {
                        case CK_STEAM_DECK:
                            a_l = uv(0.09f, 0.04f); a_dpad = uv(0.06f, 0.19f); a_sel = uv(0.115f, 0.10f);
                            a_r = uv(0.91f, 0.04f); a_x = uv(0.94f, 0.13f); a_a = uv(0.97f, 0.20f);
                            a_b = uv(0.94f, 0.27f); a_y = uv(0.91f, 0.20f); a_start = uv(0.885f, 0.10f);
                            break;
                        case CK_STEAM_CTRL:
                            a_l = uv(0.21f, 0.08f); a_dpad = uv(0.18f, 0.26f); a_sel = uv(0.33f, 0.15f);
                            a_r = uv(0.79f, 0.08f); a_x = uv(0.82f, 0.18f); a_a = uv(0.88f, 0.26f);
                            a_b = uv(0.82f, 0.34f); a_y = uv(0.75f, 0.26f); a_start = uv(0.67f, 0.15f);
                            break;
                        case CK_PS:
                            a_l = uv(0.18f, 0.15f); a_dpad = uv(0.175f, 0.525f); a_sel = uv(0.255f, 0.35f);
                            a_r = uv(0.82f, 0.15f); a_x = uv(0.825f, 0.41f); a_a = uv(0.895f, 0.525f);
                            a_b = uv(0.825f, 0.64f); a_y = uv(0.745f, 0.525f); a_start = uv(0.745f, 0.35f);
                            break;
                        case CK_XBOX:
                            a_l = uv(0.23f, 0.11f); a_dpad = uv(0.36f, 0.68f); a_sel = uv(0.42f, 0.44f);
                            a_r = uv(0.77f, 0.11f); a_x = uv(0.77f, 0.33f); a_a = uv(0.84f, 0.43f);
                            a_b = uv(0.77f, 0.54f); a_y = uv(0.695f, 0.43f); a_start = uv(0.58f, 0.44f);
                            break;
                        case CK_SWITCH:
                            a_l = uv(0.23f, 0.06f); a_dpad = uv(0.35f, 0.51f); a_sel = uv(0.375f, 0.215f);
                            a_r = uv(0.77f, 0.06f); a_x = uv(0.76f, 0.225f); a_a = uv(0.84f, 0.32f);
                            a_b = uv(0.76f, 0.415f); a_y = uv(0.685f, 0.32f); a_start = uv(0.625f, 0.215f);
                            break;
                        default:
                            a_l = uv(0.25f, 0.12f); a_dpad = uv(0.225f, 0.44f); a_sel = uv(0.42f, 0.435f);
                            a_r = uv(0.75f, 0.12f); a_x = uv(0.78f, 0.36f); a_a = uv(0.84f, 0.44f);
                            a_b = uv(0.78f, 0.525f); a_y = uv(0.72f, 0.44f); a_start = uv(0.58f, 0.435f);
                            break;
                    }

                    struct Callout { const char* name; int idx; ImVec2 anchor; bool left; int row; int total_rows; };
                    const Callout callouts[9] = {
                        {"L",      8,  a_l,     true,  0, 3},
                        {"D-Pad",  0,  a_dpad,  true,  1, 3},
                        {"Select", 11, a_sel,   true,  2, 3},
                        {"R",      9,  a_r,     false, 0, 6},
                        {"X",      6,  a_x,     false, 1, 6},
                        {"A",      4,  a_a,     false, 2, 6},
                        {"B",      5,  a_b,     false, 3, 6},
                        {"Y",      7,  a_y,     false, 4, 6},
                        {"Start",  10, a_start, false, 5, 6},
                    };
                    const float pill_h = 26.0f;
                    for (const auto& c : callouts) {
                        const float px = c.left ? (well_p0.x + 8.0f) : (well_p1.x - col_w - 8.0f);
                        const float step = (well_h - 16.0f) / float(c.total_rows);
                        const float py = well_p0.y + 8.0f + c.row * step + (step - pill_h) * 0.5f;
                        const bool waiting = (g_rebind_idx == c.idx && g_rebind_is_pad);
                        const bool hi = waiting || (g_hovered_action == c.idx);
                        const ImVec2 edge(c.left ? (px + col_w) : px, py + pill_h * 0.5f);
                        const ImU32 line_col = waiting ? IM_COL32(236, 168, 48, 240)
                                             : hi      ? IM_COL32(84, 198, 255, 240)
                                                       : IM_COL32(110, 155, 220, 115);
                        dl->AddLine(edge, c.anchor, line_col, hi ? 2.0f : 1.1f);
                        dl->AddCircleFilled(c.anchor, hi ? 4.0f : 2.8f, line_col);

                        std::string val_str = waiting ? "..."
                                            : (opts.gamepad_bindings ? pad_button_label(opts.gamepad_bindings[c.idx], resolved_style) : "—");
                        char lbl[64];
                        std::snprintf(lbl, sizeof(lbl), "%s: %s##p_%d", c.name, val_str.c_str(), c.idx);
                        ImGui::SetCursorScreenPos(ImVec2(px, py));
                        if (waiting) {
                            ImGui::PushStyleColor(ImGuiCol_Button, ImVec4(0.86f, 0.58f, 0.14f, 0.94f));
                            ImGui::PushStyleColor(ImGuiCol_ButtonHovered, ImVec4(0.92f, 0.64f, 0.18f, 0.98f));
                        } else if (hi) {
                            ImGui::PushStyleColor(ImGuiCol_Button, ImVec4(0.14f, 0.42f, 0.72f, 0.90f));
                            ImGui::PushStyleColor(ImGuiCol_ButtonHovered, ImVec4(0.18f, 0.50f, 0.82f, 0.96f));
                        }
                        if (ImGui::Button(lbl, ImVec2(col_w, pill_h))) {
                            g_rebind_idx = waiting ? -1 : c.idx;
                            g_rebind_is_pad = true;
                        }
                        if (waiting || hi) ImGui::PopStyleColor(2);
                    }
                    ImGui::EndChild();
                    ImGui::PopStyleVar();
                };

                if (side_by_side) {
                    draw_left_settings();
                    ImGui::SameLine(0.0f, 10.0f);
                    draw_right_schematic();
                } else {
                    draw_right_schematic();
                    ImGui::Spacing();
                    draw_left_settings();
                }
            } else {
                // Keyboard & Shortcuts sub-tab
                begin_frosted_card("##card_ctrl_map", 296.0f);
                draw_section_title(
                    "Keyboard Mapping",
                    g_rebind_idx >= 0 ? "Listening... (Esc cancels)" : "Click any key to remap");
                struct BindRow { const char* name; int idx; };
                const BindRow order[12] = {
                    {"A Button", 4}, {"B Button", 5},
                    {"X Button", 6}, {"Y Button", 7},
                    {"L Shoulder", 8}, {"R Shoulder", 9},
                    {"Start", 10}, {"Select", 11},
                    {"D-Pad Up", 0}, {"D-Pad Down", 1},
                    {"D-Pad Left", 2}, {"D-Pad Right", 3},
                };
                const float col_w = (ImGui::GetContentRegionAvail().x - 10.0f) * 0.5f;
                for (int r = 0; r < 12; ++r) {
                    if (r % 2 == 1) ImGui::SameLine();
                    const int idx = order[r].idx;
                    const bool waiting = (g_rebind_idx == idx && !g_rebind_is_pad);
                    std::string val_str = "—";
                    if (waiting) {
                        val_str = "Press key...";
                    } else if (opts.keyboard_bindings) {
                        const int sc = opts.keyboard_bindings[idx];
                        const char* kn = sc > 0 ? SDL_GetScancodeName(static_cast<SDL_Scancode>(sc)) : "Unbound";
                        val_str = (kn && kn[0]) ? kn : "Unbound";
                    }
                    char btn_lbl[96];
                    std::snprintf(btn_lbl, sizeof(btn_lbl), "%s :  %s##nds_bind_%d", order[r].name, val_str.c_str(), idx);
                    if (waiting) {
                        ImGui::PushStyleColor(ImGuiCol_Button, ImVec4(0.86f, 0.58f, 0.14f, 0.90f));
                        ImGui::PushStyleColor(ImGuiCol_ButtonHovered, ImVec4(0.92f, 0.64f, 0.18f, 0.96f));
                    }
                    if (ImGui::Button(btn_lbl, ImVec2(col_w, 30.0f))) {
                        g_rebind_idx = waiting ? -1 : idx;
                        g_rebind_is_pad = false;
                    }
                    if (waiting) ImGui::PopStyleColor(2);
                }
                ImGui::Spacing();
                if (ImGui::Button("Reset Keyboard to Defaults", ImVec2(-1.0f, 28.0f))) {
                    g_rebind_idx = -1;
                    if (opts.request_reset_keys) *opts.request_reset_keys = true;
                }
                end_frosted_card();
            }
            ImGui::Spacing();
            ImGui::TextColored(kTextMuted, "Touchscreen: Left mouse click & drag on the bottom screen  ·  Fast Forward: Tab (Toggle)");
        } else if (g_active_tab == 4) {
            // ======================== CHEATS TAB (3DS parity) ========================
            begin_frosted_card("##card_enh", 122.0f);
            draw_section_title("Quick Enhancements", "Active");
            if (opts.tab_turbo) {
                draw_apple_toggle_row("c_ff", "Fast Forward (Tab Toggle)", "Press Tab to toggle speed up ON/OFF.", opts.tab_turbo);
            }
            draw_apple_toggle_row("c_fps", "Show FPS HUD", "Displays live frame rate counter in top-left.", &g_show_fps);
            end_frosted_card();
            ImGui::Spacing();

            begin_frosted_card("##card_cheats", 140.0f);
            draw_section_title("Cheat Codes (Action Replay)", "DS Engine");
            ImGui::TextWrapped("Place Action Replay DS cheat files in this game's save folder. Save states are available live via F1–F9 (Shift+F1–F9 to save).");
            ImGui::Spacing();
            ImGui::TextColored(kTextMuted, "Tip: Press Shift+F1 to quick-save and F1 to quick-load at any time.");
            end_frosted_card();
        } else {
            // ======================== GENERAL TAB (3DS parity) ========================
            begin_frosted_card("##card_gen", 180.0f);
            draw_section_title("BlueOrb Nintendo DS Runtime", "Native");
            ImGui::TextWrapped("Powered by RetroPortingToolKit/ndsrecomp (GPL-3.0) with recompiled FreeBIOS ARM9/ARM7 (BSD-2-Clause), Direct Boot, Host RTC, and 512 KB SPI Flash save persistence.");
            ImGui::Spacing();
            ImGui::TextColored(ImVec4(0.45f, 0.88f, 0.62f, 1.0f),
                               "Compatible with BlueOrb Pokémon Bank (Gen 4 & Gen 5 — WIP).");
            ImGui::Spacing();
            ImGui::TextColored(kTextMuted,
                               "Note: Gen 5 (DSi-Enhanced) support is experimental in ndsrecomp.");
            end_frosted_card();
        }

        ImGui::EndChild();

        ImGui::Separator();
        ImGui::Spacing();
        ImGui::TextColored(kTextMuted, "FPS: %.1f   ·   Esc / Home: Resume Game", g_fps_value);
        ImGui::End();

        static bool s_prev_fps = false;
        static int s_prev_glyph = 0;
        static int s_prev_prof = 0;
        static bool s_prev_turbo = true;
        const bool cur_turbo = opts.tab_turbo ? *opts.tab_turbo : true;
        const bool any_req =
            g_settings_dirty ||
            (opts.request_apply_display && *opts.request_apply_display) ||
            (opts.request_apply_fullscreen && *opts.request_apply_fullscreen) ||
            (opts.request_apply_scale && *opts.request_apply_scale) ||
            (opts.request_apply_audio && *opts.request_apply_audio) ||
            (opts.request_reset_keys && *opts.request_reset_keys) ||
            (opts.request_reset_pad && *opts.request_reset_pad) ||
            (g_show_fps != s_prev_fps) ||
            (g_glyph_style != s_prev_glyph) ||
            (g_ctrl_profile != s_prev_prof) ||
            (cur_turbo != s_prev_turbo);
        if (any_req) {
            g_settings_dirty = false;
            s_prev_fps = g_show_fps;
            s_prev_glyph = g_glyph_style;
            s_prev_prof = g_ctrl_profile;
            s_prev_turbo = cur_turbo;
            save_hud_settings(opts);
        }
    }

    ImGui::Render();

    // Save & reset SDL2 logical size / viewport / scale so ImGui draws full-window at crisp Retina resolution
    int prev_lw = 0, prev_lh = 0;
    SDL_RenderGetLogicalSize(renderer, &prev_lw, &prev_lh);
    SDL_Rect prev_vp{};
    SDL_RenderGetViewport(renderer, &prev_vp);
    float prev_sx = 1.0f, prev_sy = 1.0f;
    SDL_RenderGetScale(renderer, &prev_sx, &prev_sy);

    int out_w = win_w, out_h = win_h;
    SDL_GetRendererOutputSize(renderer, &out_w, &out_h);
    const float fb_sx = (win_w > 0 && out_w > 0) ? ((float)out_w / (float)win_w) : 1.0f;
    const float fb_sy = (win_h > 0 && out_h > 0) ? ((float)out_h / (float)win_h) : 1.0f;

    if (prev_lw != 0 || prev_lh != 0) {
        SDL_RenderSetLogicalSize(renderer, 0, 0);
    }
    SDL_RenderSetViewport(renderer, nullptr);
    SDL_RenderSetScale(renderer, fb_sx, fb_sy);

    ImGui_ImplSDLRenderer2_RenderDrawData(ImGui::GetDrawData());

    if (prev_lw != 0 || prev_lh != 0) {
        SDL_RenderSetLogicalSize(renderer, prev_lw, prev_lh);
    }
    SDL_RenderSetScale(renderer, prev_sx, prev_sy);
    SDL_RenderSetViewport(renderer, &prev_vp);
}
