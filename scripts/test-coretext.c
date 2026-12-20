// Scratch libass smoke test. No fonts, captions or rendered frames are saved.
#include <ass/ass.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

// libass 0.17.5 can render visible .notdef boxes on terminal fallback failure.
// Do not reject intermediate font-open errors if a later face covers the glyph.
static void message(int level, const char *fmt, va_list args, void *data) {
    if (strstr(fmt, "fontselect: failed to find any fallback with glyph"))
        ++*(unsigned *)data;
    if (level <= 4) {
        vfprintf(stderr, fmt, args);
        fputc('\n', stderr);
    }
}

static int caption(ASS_Library *library, ASS_Renderer *renderer, const char *text, unsigned *missing) {
    *missing = 0;
    char script[2048];
    int size = snprintf(script, sizeof script,
        "[Script Info]\nScriptType: v4.00+\nPlayResX: 640\nPlayResY: 360\n"
        "[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, Alignment\n"
        "Style: Default,Helvetica,32,&H00FFFFFF,2\n"
        "[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n"
        "Dialogue: 0,0:00:01.00,0:00:02.00,Default,,0,0,0,,%s\n", text);
    if (size <= 0 || (size_t)size >= sizeof script) return 0;
    ASS_Track *track = ass_read_memory(library, script, (size_t)size, NULL);
    if (!track) return 0;
    int ok = !ass_render_frame(renderer, track, 500, NULL);
    size_t pixels = 0;
    for (ASS_Image *im = ass_render_frame(renderer, track, 1500, NULL); im; im = im->next) {
        if ((im->color & 255) == 255) continue;
        for (int y = 0; y < im->h; ++y)
            for (int x = 0; x < im->w; ++x)
                pixels += im->bitmap[y * im->stride + x] != 0;
    }
    if (ass_render_frame(renderer, track, 2500, NULL) || pixels <= 50 || *missing) ok = 0;
    ass_free_track(track);
    printf("%s: %zu pixels, %u fallback failures, %s\n", text, pixels, *missing, ok ? "PASS" : "FAIL");
    return ok;
}

int main(void) {
    ASS_Library *library = ass_library_init();
    if (!library) return 1;
    unsigned missing = 0;
    ass_set_message_cb(library, message, &missing);
    ASS_DefaultFontProvider *providers = NULL;
    size_t count = 0;
    ass_get_available_font_providers(library, &providers, &count);
    int ok = providers && count == 3 && providers[0] == ASS_FONTPROVIDER_NONE &&
             providers[1] == ASS_FONTPROVIDER_AUTODETECT && providers[2] == ASS_FONTPROVIDER_CORETEXT;
    if (!ok) fprintf(stderr, "Expected CoreText as sole concrete provider\n");
    free(providers);
    ASS_Renderer *renderer = ass_renderer_init(library);
    if (!renderer) return 1;
    ass_set_frame_size(renderer, 640, 360);
    ass_set_fonts(renderer, NULL, "Helvetica", ASS_FONTPROVIDER_CORETEXT, NULL, 0);
    ok &= caption(library, renderer, "Café — AssetVault", &missing);
    ok &= caption(library, renderer, "مرحبا بالعالم", &missing);
    ok &= caption(library, renderer, "日本語字幕", &missing);
    ok &= caption(library, renderer, "{\\fnHiragino Sans}日本語字幕", &missing);
    ass_renderer_done(renderer);
    ass_library_done(library);
    return ok ? 0 : 1;
}
