/*
 * Copyright (c) 2026 Mani Weber
 * SPDX-License-Identifier: MIT
 */

export { mergeWasm } from './merge.js';
export { packageFolder, pluginPackage, tar, type PackageFiles } from './bundle.js';
export { measureTail } from './tail.js';
// parts to a plugin: the one way (the CLI's compilePlugin and a host that compiles its own parts)
export { buildPlugin, samplesFor, soundOf } from './build.js';
export { MAX_SOUNDFILE_PARTS, type PluginSample } from './samples.js';
export { configure, nameLabel, soundfilesOf, pluginModule, pluginDescription, paramId, midiChannelOf, withTail, type FaustJson, type FaustPart, type PluginInfo } from './plugin.js';
// a patch's presets: the file beside it, the one rule of what a preset sets
export { parsePresets, presetsFileOf, presetsText, presetValue, type PluginPreset } from './presets.js';
// a control's Faust metadata as this package reads it — a host's UI reads it alike (one meaning, Faust's)
export { menuOf, isHidden, midiBits, midiCcOf, scaleOf, SYNC_BITS, type FaustControlMeta } from './plugin.js';
export { partBetween, positionOf, valueAt, valueBetween, valueMovedBy, type ControlScale } from './scale.js';
export { decimalsOf, numberText, valueTextOf } from './text.js';
export { PluginGui, askMessage, connect, gestureMessage, hostMessage, readHost, readSound, readState, soundMessage, valueMessage, type BargraphDescription, type ParamDescription, type ParamRef, type PluginDescription, type PluginSound, type PluginState } from './gui.js';
export { compilePlugin, definesEffect, faustParts, namedAs, namedSource, voicesOf, wrapOf, type Compiler, type Wrap, type Faustwasm, type GuiSizeOf, type Sounds } from './compile.js';
export { declaredOf, paramIdOf, type Declared } from './plugin.js';
export { librariesUsed, libraryNotices, toCheck } from './libraries.js';
