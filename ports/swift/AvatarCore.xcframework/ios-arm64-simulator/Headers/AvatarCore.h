#ifndef AVATAR_CORE_H
#define AVATAR_CORE_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#define AVATAR_STATUS_OK 0
#define AVATAR_STATUS_UNKNOWN_TYPE 1
#define AVATAR_STATUS_UNKNOWN_VERSION 2
#define AVATAR_STATUS_GENOME_LENGTH 3
#define AVATAR_STATUS_UNKNOWN_MOOD 4
#define AVATAR_STATUS_INVALID_ARGUMENT 5
#define AVATAR_STATUS_RENDER_ERROR 6
#define AVATAR_STATUS_PANIC 7

/* Pure, reentrant rendering; no caller buffers are retained. Strings must be
 * NUL-terminated UTF-8. genome_ptr must address genome_len readable bytes.
 * out_json must address a writable pointer and must not alias any input.
 * On success it receives canonical tree JSON, owned by the caller until freed
 * with avatar_string_free. On failure it is set to NULL (if non-NULL itself).
 * NULL inputs are rejected; invalid non-NULL pointers remain caller errors. */
int32_t avatar_render_tree_json(const uint8_t *genome_ptr, size_t genome_len,
                               const char *type_cstr, uint32_t version,
                               const char *mood_cstr, char **out_json);

/* Accepts NULL, or a live string returned by avatar_render_tree_json exactly
 * once. Rust's allocator must free its own allocations, not Swift's or C's. */
void avatar_string_free(char *ptr);

/* Draws a stored avatar as a finished square image, size_px pixels on each
 * edge: sRGB RGBA8, rows top first, tightly packed. Pure and reentrant like
 * the tree call, with the same input rules. drop_ground_shadow (leave out the
 * creature's ground shadow) and straight_alpha (return straight rather than
 * premultiplied alpha) must each be 0 or 1; a NULL argument or another flag
 * value returns AVATAR_STATUS_INVALID_ARGUMENT before anything else is
 * checked. Then come the tree call's checks, in the same order, and only
 * then size_px, which must be 1 to 2048 or the call returns
 * AVATAR_STATUS_INVALID_ARGUMENT. So a stored avatar whose type, version or
 * genome length this build refuses is reported as such whatever size was
 * asked for. A rasterizer failure returns
 * AVATAR_STATUS_RENDER_ERROR.
 * out_pixels and out_len must be writable and must not alias each other or
 * any input. Each non-NULL output is first set to NULL or 0, and a NULL
 * output is refused, so after any failure the outputs given hold NULL and 0.
 * On success *out_pixels receives a new allocation of exactly *out_len =
 * size_px * size_px * 4 bytes, owned by the caller until freed with
 * avatar_image_free. No later call invalidates it. */
int32_t avatar_render_image(const uint8_t *genome_ptr, size_t genome_len,
                            const char *type_cstr, uint32_t version,
                            const char *mood_cstr, uint32_t size_px,
                            uint32_t drop_ground_shadow,
                            uint32_t straight_alpha, uint8_t **out_pixels,
                            size_t *out_len);

/* Accepts NULL (any len), or a live pointer returned by avatar_render_image
 * with exactly the length returned with it, exactly once. */
void avatar_image_free(uint8_t *pixels, size_t len);

/* Writes the colour that identifies a stored avatar, computed from its genome
 * without drawing it, to *out_r, *out_g and *out_b as sRGB 8-bit channels.
 * Wild and the six newer types that read wild's 16,384-byte genome give
 * wild's body colour for it, the same for every one of these types; classic
 * gives its body's base colour. Pure and reentrant like the tree call, with
 * the same input rules; nothing is allocated, so nothing needs freeing.
 * out_r, out_g and out_b must be writable and must not alias each other or
 * any input. Each non-NULL output is first set to 0, and a NULL argument
 * returns AVATAR_STATUS_INVALID_ARGUMENT before anything else is checked.
 * Then come the tree call's checks, in the same order and with the same
 * statuses: type, version, then genome length. */
int32_t avatar_identity_colour(const uint8_t *genome_ptr, size_t genome_len,
                               const char *type_cstr, uint32_t version,
                               uint8_t *out_r, uint8_t *out_g,
                               uint8_t *out_b);

/* Writes the colour an app draws behind a stored avatar, computed from its
 * genome without drawing it, to *out_r, *out_g and *out_b as sRGB 8-bit
 * channels: a light tint whose hue follows the avatar's identity colour, as
 * avatar_identity_colour gives it, turned as genome bytes 16,000 and 16,001
 * pick. Only the types avatar_type_info lists have a background.
 * creature.classic has none: it returns AVATAR_STATUS_UNKNOWN_TYPE at every
 * version and genome length, although avatar_identity_colour accepts it, and
 * an app draws no background for it, as for any type it cannot draw.
 * Arguments, checks and statuses are those of avatar_identity_colour: each
 * non-NULL output is first set to 0, a NULL argument returns
 * AVATAR_STATUS_INVALID_ARGUMENT before anything else is checked, and then
 * come type, version and genome length, in that order. The outputs are
 * written only on success, and nothing is allocated. */
int32_t avatar_background_colour(const uint8_t *genome_ptr, size_t genome_len,
                                 const char *type_cstr, uint32_t version,
                                 uint8_t *out_r, uint8_t *out_g,
                                 uint8_t *out_b);

/* Writes the identity colour for a dark page to *out_r, *out_g and *out_b as
 * sRGB 8-bit channels: the colour avatar_identity_colour gives, made to read
 * on a dark page. In OKLCH it keeps that colour's hue, holds its lightness
 * to 0.72 to 0.82 and its chroma to at most 0.13. Arguments, checks and
 * statuses are those of avatar_identity_colour, creature.classic included:
 * each non-NULL output is first set to 0, a NULL argument returns
 * AVATAR_STATUS_INVALID_ARGUMENT before anything else is checked, and then
 * come type, version and genome length, in that order. The outputs are
 * written only on success, and nothing is allocated. */
int32_t avatar_identity_colour_dark(const uint8_t *genome_ptr,
                                    size_t genome_len, const char *type_cstr,
                                    uint32_t version, uint8_t *out_r,
                                    uint8_t *out_g, uint8_t *out_b);

/* Writes the background colour for a dark page to *out_r, *out_g and *out_b
 * as sRGB 8-bit channels. In OKLCH it is a deep tint, at lightness 0.27 and
 * chroma 0.045, in the hue of the background avatar_background_colour gives.
 * When the identity colour's lightness is below 0.56, a dark creature that
 * would vanish on that tint, it is instead a lighter card in the identity
 * colour's own hue, which genome bytes 16,000 and 16,001 do not change.
 * Arguments, checks and statuses are those of avatar_background_colour:
 * creature.classic, which has no background, returns
 * AVATAR_STATUS_UNKNOWN_TYPE at every version and genome length. */
int32_t avatar_background_colour_dark(const uint8_t *genome_ptr,
                                      size_t genome_len, const char *type_cstr,
                                      uint32_t version, uint8_t *out_r,
                                      uint8_t *out_g, uint8_t *out_b);

/* One creature type a person can pick for an avatar, as avatar_type_info
 * writes it. Every pointer is static: it stays valid for the life of the
 * process and must not be freed.
 * wire: the type string stored with an avatar, such as "creature.wild",
 *   NUL-terminated UTF-8.
 * label: the name a person sees, NUL-terminated UTF-8.
 * current_version: the version to write for a new avatar of this type, or
 *   when an avatar changes to this type. It moves to a newer version only in
 *   a release after every app can draw that version: a version first ships
 *   in versions, and becomes current_version in a later release.
 * versions, version_count: every version this library draws, oldest first.
 *   A reader must draw any of them, because a stored avatar keeps the
 *   version it was written at. */
typedef struct AvatarTypeInfo {
    const char *wire;
    const char *label;
    uint32_t current_version;
    const uint32_t *versions;
    size_t version_count;
} AvatarTypeInfo;

/* The layout above, on the 64-bit targets the library ships for. The Rust
 * side asserts the same size and offsets, so a change to either side fails
 * to build. */
#if UINTPTR_MAX == UINT64_MAX
#ifdef __cplusplus
#define AVATAR_CORE_LAYOUT(test, message) static_assert(test, message)
#else
#define AVATAR_CORE_LAYOUT(test, message) _Static_assert(test, message)
#endif
AVATAR_CORE_LAYOUT(sizeof(AvatarTypeInfo) == 40, "AvatarTypeInfo is 40 bytes");
AVATAR_CORE_LAYOUT(offsetof(AvatarTypeInfo, current_version) == 16,
                   "AvatarTypeInfo.current_version at 16");
AVATAR_CORE_LAYOUT(offsetof(AvatarTypeInfo, versions) == 24,
                   "AvatarTypeInfo.versions at 24");
AVATAR_CORE_LAYOUT(offsetof(AvatarTypeInfo, version_count) == 32,
                   "AvatarTypeInfo.version_count at 32");
#undef AVATAR_CORE_LAYOUT
#endif

/* How many creature types a person can pick. creature.classic is not among
 * them: it is no longer offered, though the calls above still draw it. */
size_t avatar_type_count(void);

/* Writes the creature type at index, 0 to avatar_type_count() - 1 in the
 * order an app shows them, to *out. A NULL out or an index past the last
 * type returns AVATAR_STATUS_INVALID_ARGUMENT; after any failure a non-NULL
 * out holds NULL pointers and zeros. Nothing is allocated, so nothing needs
 * freeing. */
int32_t avatar_type_info(size_t index, AvatarTypeInfo *out);

#ifdef __cplusplus
}
#endif

#endif
