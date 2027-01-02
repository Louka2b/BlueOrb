#pragma once

#ifndef SDL_MAIN_HANDLED
#define SDL_MAIN_HANDLED
#endif
#include <SDL.h>

struct BlueOrbNdsHudOptions {
    bool* running = nullptr;
    bool* fullscreen = nullptr;
    bool* screen_gap = nullptr;
    int* screen_gap_size = nullptr;
    bool* tab_turbo = nullptr;
    bool* fast_forward_active = nullptr;
    int* window_scale = nullptr;
    int* screen_layout = nullptr;       // 0=LargeTop, 1=Stacked, 2=SideBySide, 3=Separate, 4=TopOnly, 5=BottomOnly
    bool* swap_screens = nullptr;
    int* internal_resolution = nullptr; // 1, 2, 3, 4, 6
    int* texture_upscale = nullptr;     // 1, 2, 4
    int* antialiasing = nullptr;        // 0, 2, 4, 8
    bool* frame_interpolation = nullptr;
    bool* audio_mute = nullptr;
    float* audio_volume = nullptr;
    bool* request_apply_display = nullptr;
    bool* request_apply_fullscreen = nullptr;
    bool* request_apply_scale = nullptr;
    bool* request_apply_audio = nullptr;
    int* keyboard_bindings = nullptr;       // 12 SDL_Scancode values (Up,Down,Left,Right,A,B,X,Y,L,R,Start,Select)
    int* gamepad_bindings = nullptr;        // 12 button+1 values
    bool* custom_gamepad_bindings = nullptr;
    const char* controller_name = nullptr;
    bool* request_reset_keys = nullptr;
    bool* request_reset_pad = nullptr;
};

void blueorb_nds_hud_init(SDL_Window* window, SDL_Renderer* renderer);
void blueorb_nds_hud_shutdown();
bool blueorb_nds_hud_is_open();
bool blueorb_nds_hud_process_event(const SDL_Event& event);
void blueorb_nds_hud_render(SDL_Renderer* renderer, unsigned window_index, const BlueOrbNdsHudOptions& opts);
