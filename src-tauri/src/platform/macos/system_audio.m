// A Core Audio process tap on everything the Mac plays except Hams itself,
// read through a private aggregate device that holds only the tap. Frames are
// handed to Rust as mono float.

#import <CoreAudio/AudioHardwareTapping.h>
#import <CoreAudio/CATapDescription.h>
#import <CoreAudio/CoreAudio.h>
#import <Foundation/Foundation.h>
#include <stdlib.h>
#include <unistd.h>

typedef void (*hams_frames_fn)(const float *mono, uint32_t frames, uint32_t rate, void *context);

#define HAMS_BLOCK 4096

typedef struct {
    AudioObjectID tap;
    AudioObjectID device;
    AudioDeviceIOProcID proc;
    void *queue; // retained dispatch_queue_t
} hams_tap;

int hams_system_audio_supported(void) {
    if (@available(macOS 14.2, *)) {
        return 1;
    }
    return 0;
}

static AudioObjectPropertyAddress hams_address(AudioObjectPropertySelector selector) {
    AudioObjectPropertyAddress address = { selector, kAudioObjectPropertyScopeGlobal, kAudioObjectPropertyElementMain };
    return address;
}

static void hams_release(hams_tap *state) {
    if (@available(macOS 14.2, *)) {
        if (state->proc) {
            AudioDeviceStop(state->device, state->proc);
            AudioDeviceDestroyIOProcID(state->device, state->proc);
        }
        if (state->device != kAudioObjectUnknown) {
            AudioHardwareDestroyAggregateDevice(state->device);
        }
        if (state->tap != kAudioObjectUnknown) {
            AudioHardwareDestroyProcessTap(state->tap);
        }
    }
    if (state->queue) {
        dispatch_queue_t queue = (__bridge_transfer dispatch_queue_t)state->queue;
        // Wait for a callback in flight before the caller frees its context.
        dispatch_sync(queue, ^{});
    }
    free(state);
}

void *hams_system_audio_start(hams_frames_fn frames, void *context, int32_t *status) {
    if (@available(macOS 14.2, *)) {
        @autoreleasepool {
            hams_tap *state = calloc(1, sizeof(hams_tap));
            if (!state) return NULL;

            // Hams' own sounds stay out of the recording.
            AudioObjectPropertyAddress translate = hams_address(kAudioHardwarePropertyTranslatePIDToProcessObject);
            pid_t pid = getpid();
            AudioObjectID own = kAudioObjectUnknown;
            UInt32 size = sizeof(own);
            AudioObjectGetPropertyData(kAudioObjectSystemObject, &translate, sizeof(pid), &pid, &size, &own);
            NSArray<NSNumber *> *excluded = own == kAudioObjectUnknown ? @[] : @[ @(own) ];

            CATapDescription *description = [[CATapDescription alloc] initStereoGlobalTapButExcludeProcesses:excluded];
            description.name = @"Hams call audio";
            description.UUID = [NSUUID UUID];
            description.privateTap = YES;
            description.muteBehavior = CATapUnmuted;

            *status = AudioHardwareCreateProcessTap(description, &state->tap);
            if (*status != noErr) {
                hams_release(state);
                return NULL;
            }

            AudioStreamBasicDescription format = {0};
            AudioObjectPropertyAddress format_address = hams_address(kAudioTapPropertyFormat);
            size = sizeof(format);
            *status = AudioObjectGetPropertyData(state->tap, &format_address, 0, NULL, &size, &format);
            if (*status != noErr || !(format.mFormatFlags & kAudioFormatFlagIsFloat) || format.mBitsPerChannel != 32) {
                if (*status == noErr) *status = kAudioDeviceUnsupportedFormatError;
                hams_release(state);
                return NULL;
            }

            NSDictionary *aggregate = @{
                @kAudioAggregateDeviceNameKey : @"Hams call audio",
                @kAudioAggregateDeviceUIDKey : [[NSUUID UUID] UUIDString],
                @kAudioAggregateDeviceIsPrivateKey : @YES,
                @kAudioAggregateDeviceTapAutoStartKey : @YES,
                @kAudioAggregateDeviceTapListKey : @[ @{
                    @kAudioSubTapUIDKey : description.UUID.UUIDString,
                    @kAudioSubTapDriftCompensationKey : @YES,
                } ],
            };
            *status = AudioHardwareCreateAggregateDevice((__bridge CFDictionaryRef)aggregate, &state->device);
            if (*status != noErr) {
                hams_release(state);
                return NULL;
            }

            dispatch_queue_t queue = dispatch_queue_create("com.wusla.hams.system-audio", DISPATCH_QUEUE_SERIAL);
            state->queue = (__bridge_retained void *)queue;
            uint32_t rate = (uint32_t)format.mSampleRate;

            *status = AudioDeviceCreateIOProcIDWithBlock(&state->proc, state->device, queue,
                ^(__unused const AudioTimeStamp *now, const AudioBufferList *input, __unused const AudioTimeStamp *input_time,
                  __unused AudioBufferList *output, __unused const AudioTimeStamp *output_time) {
                    if (!input || input->mNumberBuffers == 0) return;
                    const AudioBuffer *first = &input->mBuffers[0];
                    UInt32 channels = first->mNumberChannels;
                    if (!channels || !first->mData) return;
                    UInt32 total = first->mDataByteSize / (sizeof(float) * channels);
                    float mono[HAMS_BLOCK];
                    for (UInt32 start = 0; start < total; start += HAMS_BLOCK) {
                        UInt32 count = total - start < HAMS_BLOCK ? total - start : HAMS_BLOCK;
                        for (UInt32 i = 0; i < count; i++) {
                            // Interleaved channels in one buffer, or one buffer per channel.
                            float sum = 0;
                            UInt32 mixed = 0;
                            for (UInt32 b = 0; b < input->mNumberBuffers; b++) {
                                const AudioBuffer *buffer = &input->mBuffers[b];
                                if (!buffer->mData || buffer->mNumberChannels != channels) continue;
                                if ((start + i + 1) * channels * sizeof(float) > buffer->mDataByteSize) continue;
                                const float *data = (const float *)buffer->mData + (size_t)(start + i) * channels;
                                for (UInt32 c = 0; c < channels; c++) sum += data[c];
                                mixed += channels;
                            }
                            mono[i] = mixed ? sum / mixed : 0;
                        }
                        frames(mono, count, rate, context);
                    }
                });
            if (*status == noErr) *status = AudioDeviceStart(state->device, state->proc);
            if (*status != noErr) {
                hams_release(state);
                return NULL;
            }
            return state;
        }
    }
    *status = kAudioHardwareUnsupportedOperationError;
    return NULL;
}

void hams_system_audio_stop(void *handle) {
    if (handle) hams_release((hams_tap *)handle);
}
