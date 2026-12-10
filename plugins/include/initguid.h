#pragma once
#define DEFINE_GUID(name,a,b,c,...) static constexpr GUID name={a,b,c,{__VA_ARGS__}}
