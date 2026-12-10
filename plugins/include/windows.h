// Linux declarations needed by the public Far wide plugin ABI.
#pragma once
#include <stdint.h>
#include <stddef.h>
#define WINAPI
#define WINAPIV
#define TRUE 1
#define FALSE 0
#define ARRAYSIZE(a) (sizeof(a)/sizeof(*(a)))
typedef uint32_t DWORD, COLORREF;
typedef uint16_t WORD;
typedef int32_t BOOL;
typedef void *HANDLE, *LPSECURITY_ATTRIBUTES;
typedef struct { uint32_t Data1; uint16_t Data2, Data3; uint8_t Data4[8]; } GUID;
typedef struct {int16_t X,Y;} COORD;
typedef struct {int32_t left,top,right,bottom;} RECT;
typedef struct {uint32_t dwLowDateTime,dwHighDateTime;} FILETIME;
typedef struct {
    uint16_t EventType, padding;
    union {
        struct {
            int32_t bKeyDown;
            uint16_t wRepeatCount, wVirtualKeyCode, wVirtualScanCode;
            union { uint16_t UnicodeChar; char AsciiChar; } uChar;
            uint32_t dwControlKeyState;
        } KeyEvent;
        uint32_t Storage[4];
    } Event;
} INPUT_RECORD;
