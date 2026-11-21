# Créditos y licencias

Pulso es software libre, publicado bajo la **GNU General Public License v3 o posterior** (GPL-3.0-or-later). Puedes usarlo, estudiarlo, modificarlo y compartirlo según esa licencia. Se distribuye **sin garantía**. El texto completo está en el archivo LICENSE.

## Servicios y datos

- **LRCLIB** (lrclib.net): letras, incluidas las sincronizadas. Servicio abierto.
- **AcoustID** (acoustid.org): identificación de canciones por huella de sonido. Servicio gratuito para uso no comercial; su base de datos se alimenta de las aportaciones de la comunidad.
- **MusicBrainz** (musicbrainz.org): datos de música y búsqueda por nombre. Sus datos principales son de dominio público (CC0).
- **Chromaprint**: algoritmo de huella de sonido de Lukáš Lalinský. Pulso usa su adaptación a Rust, *rusty-chromaprint*.

Pulso se presenta ante estos servicios con su nombre, su versión y la dirección de su proyecto, como piden sus condiciones de uso.

## Componentes principales

- **Slint**: la interfaz gráfica (GPL-3.0).
- **Symphonia**: decodificación de MP3, FLAC, OGG, AAC, ALAC y WAV (MPL-2.0).
- **rodio y cpal**: salida de audio.
- **lofty**: lectura y escritura de etiquetas.
- **SQLite** (a través de rusqlite): la biblioteca; SQLite es de dominio público.
- **ureq y rustls**: conexiones seguras a internet.
- **winit, femtovg y rfd**: ventana, dibujo y selector de carpetas.

## Todos los componentes, por licencia

Los textos completos de las licencias están en el archivo THIRD-PARTY-LICENSES.txt, junto al programa y en el repositorio.

- MIT OR Apache-2.0 (140): ahash 0.8.12, allocator-api2 0.2.21, annotate-snippets 0.12.18, anstyle 1.0.14, arboard 3.7.0, arrayvec 0.7.8, base64 0.22.1, base64 0.23.1, bitflags 2.13.2, by_address 1.2.1, cfg-if 1.0.5, chrono 0.4.45, const-field-offset 0.2.1, const-field-offset-macro 0.2.1, countme 3.0.1, crc32fast 1.5.5, critical-section 1.2.0, crossbeam-channel 0.5.17, crossbeam-deque 0.8.8, crossbeam-epoch 0.9.21, crossbeam-utils 0.8.23, dasp_sample 0.11.0, data-url 0.3.2, displaydoc 0.2.7, either 1.19.0, euclid 0.22.14, fdeflate 0.3.7, femtovg 0.27.0, field-offset 0.3.6, flate2 1.1.11, font-types 0.12.7, form_urlencoded 1.2.2, getrandom 0.2.17, gif 0.14.2, hashbrown 0.14.5, hashbrown 0.16.1, hashbrown 0.17.1, hashlink 0.9.1, heck 0.5.0, htmlparser 0.2.1, idna 1.1.0, image 0.25.10, image-webp 0.2.4, itertools 0.15.0, itoa 1.0.19, keyboard-types 0.7.0, lazy_static 1.5.1, libc 0.2.191, lofty 0.22.4, lofty_attr 0.11.1, log 0.4.35, lyon_algorithms 1.0.22, lyon_extra 1.1.0, lyon_geom 1.0.20, lyon_path 1.0.19, memmap2 0.9.12, num-bigint 0.4.8, num-complex 0.4.6, num-integer 0.1.47, num-rational 0.4.2, num-traits 0.2.19, ogg_pager 0.7.2, once_cell 1.21.4, paste 1.0.15, percent-encoding 2.3.2, pin-utils 0.1.1, png 0.18.1, polycool 0.4.0, primal-check 0.3.4, proc-macro-crate 3.5.0, proc-macro2 1.0.107, quote 1.0.47, rayon 1.12.0, rayon-core 1.13.0, read-fonts 0.41.0, rodio 0.21.1, rowan 0.17.0, roxmltree 0.21.2, rustfft 6.4.1, rustls-pki-types 1.16.0, rustversion 1.0.23, scopeguard 1.2.0, serde 1.0.229, serde_core 1.0.229, serde_derive 1.0.229, serde_json 1.0.154, simdutf8 0.1.5, siphasher 1.0.4, skrifa 0.44.0, smallvec 1.16.5, smol_str 0.2.2, smol_str 0.3.7, snafu 0.8.9, snafu-derive 0.8.9, softbuffer 0.4.8, stable_deref_trait 1.2.1, strength_reduce 0.2.4, syn 2.0.119, syn 3.0.10, sys-locale 0.3.2, text-size 1.1.1, thiserror 2.0.21, thiserror-impl 2.0.21, toml_datetime 1.1.3+spec-1.1.0, toml_edit 0.25.19+spec-1.1.0, toml_parser 1.1.5+spec-1.1.0, toml_writer 1.2.0+spec-1.1.0, transpose 0.2.3, typed-index-collections 3.5.0, unicase 2.10.0, unicode-bidi 0.3.18, unicode-script 0.5.9, unicode-segmentation 1.13.3, unicode-width 0.2.3, unicode-xid 0.2.6, ureq 2.12.1, url 2.5.8, vtable 0.5.0, vtable-macro 0.5.0, webbrowser 1.2.7, weezl 0.1.12, windows 0.54.0, windows 0.62.2, windows-collections 0.3.2, windows-core 0.54.0, windows-core 0.62.2, windows-future 0.3.2, windows-implement 0.60.2, windows-interface 0.59.3, windows-link 0.2.1, windows-numerics 0.3.1, windows-result 0.1.2, windows-result 0.4.1, windows-strings 0.5.1, windows-sys 0.52.0, windows-sys 0.59.0, windows-sys 0.61.2, windows-targets 0.52.6, windows-threading 0.2.1, windows_x86_64_msvc 0.52.6
- MIT (40): clru 0.6.3, color_quant 1.1.0, convert_case 0.10.0, data-encoding 2.11.1, derive_more 2.1.1, derive_more-impl 2.1.1, dlib 0.5.3, extended 0.1.0, float-cmp 0.9.0, fontdb 0.24.0, glutin-winit 0.5.0, harfrust 0.12.0, imagesize 0.15.0, libm 0.2.16, libsqlite3-sys 0.30.1, memoffset 0.9.1, natord 1.0.9, pico-args 0.5.0, pin-weak 1.1.0, pulldown-cmark 0.13.6, realfft 3.5.1, rfd 0.15.4, rgb 0.8.53, rspolib 0.1.2, rubato 0.16.2, rusqlite 0.32.1, rusty-chromaprint 0.3.0, simd-adler32 0.3.10, slab 0.4.12, strict-num 0.1.1, strum 0.28.0, strum_macros 0.28.0, synstructure 0.14.0, taffy 0.10.1, tracing 0.1.44, tracing-core 0.1.36, winnow 1.0.5, xmlwriter 0.1.0, yeslogic-fontconfig-sys 6.0.1, zmij 1.0.23
- Apache-2.0 OR MIT (26): equivalent 1.0.3, fontique 0.11.1, idna_adapter 1.2.2, indexmap 2.14.2, kurbo 0.13.1, linebender_resource_handle 0.1.1, muda 0.19.3, multiversion_no_op 1.0.0, parlance 0.1.1, parley 0.11.1, parley_data 0.11.1, pin-project 1.1.13, pin-project-internal 1.1.13, pin-project-lite 0.2.17, portable-atomic 1.15.0, resvg 0.48.1, simplecss 0.2.2, spin_on 0.1.1, svgtypes 0.16.2, swash 0.2.10, usvg 0.48.1, utf8_iter 1.1.0, utf_types 1.0.0, yazi 0.2.2, zeno 0.3.3, zeroize 1.9.1
- Unicode-3.0 (25): fixed_decimal 0.7.3, icu_collections 2.4.0, icu_decimal 2.4.0, icu_decimal_data 2.4.0, icu_locale_core 2.4.0, icu_locale_fallback 2.4.0, icu_locale_fallback_data 2.4.0, icu_normalizer 2.4.0, icu_normalizer_data 2.4.0, icu_properties 2.4.0, icu_properties_data 2.4.0, icu_provider 2.4.0, icu_segmenter 2.4.0, icu_segmenter_data 2.4.0, litemap 0.8.3, potential_utf 0.1.6, tinystr 0.8.5, writeable 0.6.4, yoke 0.8.4, yoke-derive 0.8.4, zerofrom 0.1.8, zerofrom-derive 0.1.8, zerotrie 0.2.5, zerovec 0.11.9, zerovec-derive 0.11.7
- MPL-2.0 (13): symphonia 0.5.5, symphonia-bundle-flac 0.5.5, symphonia-bundle-mp3 0.5.5, symphonia-codec-aac 0.5.5, symphonia-codec-alac 0.5.5, symphonia-codec-pcm 0.5.5, symphonia-codec-vorbis 0.5.5, symphonia-core 0.5.5, symphonia-format-isomp4 0.5.5, symphonia-format-ogg 0.5.5, symphonia-format-riff 0.5.5, symphonia-metadata 0.5.5, symphonia-utils-xiph 0.5.5
- GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0 (10): i-slint-backend-selector 1.18.1, i-slint-backend-winit 1.18.1, i-slint-common 1.18.1, i-slint-compiler 1.18.1, i-slint-core 1.18.1, i-slint-core-macros 1.18.1, i-slint-renderer-femtovg 1.18.1, i-slint-renderer-software 1.18.1, slint 1.18.1, slint-macros 1.18.1
- MIT/Apache-2.0 (7): bitflags 1.3.2, core_detect 1.0.0, fallible-iterator 0.3.0, fallible-streaming-iterator 0.1.9, quick-error 2.0.1, scoped-tls-hkt 0.1.5, unicode-vo 0.1.0
- Apache-2.0 (6): cpal 0.16.0, glutin 0.32.3, glutin_egl_sys 0.7.1, glutin_wgl_sys 0.6.1, unicode-linebreak 0.1.5, winit 0.30.13
- MIT OR Apache-2.0 OR Zlib (5): cursor-icon 1.2.0, glow 0.18.0, raw-window-handle 0.6.2, zune-core 0.5.3, zune-jpeg 0.5.15
- BSD-3-Clause (3): subtle 2.6.1, tiny-skia 0.12.0, tiny-skia-path 0.12.0
- ISC (3): libloading 0.8.9, rustls-webpki 0.103.17, untrusted 0.9.0
- Unlicense OR MIT (3): byteorder 1.5.0, byteorder-lite 0.1.0, memchr 2.8.3
- Zlib OR Apache-2.0 OR MIT (3): bytemuck 1.25.2, bytemuck_derive 1.12.1, tinyvec 1.13.3
- BSD-3-Clause OR Apache-2.0 (2): moxcms 0.8.1, pxfm 0.1.30
- BSD-3-Clause OR MIT OR Apache-2.0 (2): num_enum 0.7.6, num_enum_derive 0.7.6
- BSL-1.0 (2): clipboard-win 5.4.3, error-code 3.4.0
- CDLA-Permissive-2.0 (2): webpki-roots 0.26.11, webpki-roots 1.0.12
- MIT OR Zlib OR Apache-2.0 (2): miniz_oxide 0.8.9, miniz_oxide 0.9.1
- Zlib (2): foldhash 0.2.0, slotmap 1.1.1
- (Apache-2.0 OR MIT) AND BSD-3-Clause (1): encoding_rs 0.8.44
- (MIT OR Apache-2.0) AND Unicode-3.0 (1): unicode-ident 1.0.27
- 0BSD OR MIT OR Apache-2.0 (1): adler2 2.0.1
- Apache-2.0 / MIT (1): fnv 1.0.7
- Apache-2.0 AND ISC (1): ring 0.17.14
- Apache-2.0 AND MIT (1): dpi 0.1.2
- Apache-2.0 OR ISC OR MIT (1): rustls 0.23.46
- Apache-2.0/MIT (1): rustc-hash 1.1.0
- BSD-2-Clause (1): arrayref 0.3.9
- BSD-2-Clause OR Apache-2.0 OR MIT (1): zerocopy 0.8.63
- CC0-1.0 OR Apache-2.0 (1): imgref 1.12.3
