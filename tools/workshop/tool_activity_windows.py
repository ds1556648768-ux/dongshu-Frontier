"""Windows process-tree sampling for the workshop monitor. No external packages."""
import ctypes as C
from ctypes import wintypes as W
import os
import re
import time

K=C.WinDLL('kernel32',use_last_error=True)
PS=C.WinDLL('psapi')
NT=C.WinDLL('ntdll')
PDH=C.WinDLL('pdh')


def bind(dll,name,result,*types):
    f=getattr(dll,name); f.restype=result; f.argtypes=types
    return f


class Entry(C.Structure):
    _fields_=[('size',W.DWORD),('usage',W.DWORD),('pid',W.DWORD),('heap',C.c_size_t),
              ('module',W.DWORD),('threads',W.DWORD),('parent',W.DWORD),('priority',W.LONG),
              ('flags',W.DWORD),('name',W.WCHAR*260)]


class Mem(C.Structure):
    _fields_=[('cb',W.DWORD),('faults',W.DWORD),('peak',C.c_size_t),('rss',C.c_size_t),
              ('rest',C.c_size_t*6)]


class UString(C.Structure):
    _fields_=[('length',W.USHORT),('capacity',W.USHORT),('ptr',C.c_void_p)]


snapshot=bind(K,'CreateToolhelp32Snapshot',W.HANDLE,W.DWORD,W.DWORD)
first=bind(K,'Process32FirstW',W.BOOL,W.HANDLE,C.POINTER(Entry))
next_entry=bind(K,'Process32NextW',W.BOOL,W.HANDLE,C.POINTER(Entry))
op=bind(K,'OpenProcess',W.HANDLE,W.DWORD,W.BOOL,W.DWORD)
close=bind(K,'CloseHandle',W.BOOL,W.HANDLE)
times=bind(K,'GetProcessTimes',W.BOOL,W.HANDLE,*([C.POINTER(W.FILETIME)]*4))
mem=bind(PS,'GetProcessMemoryInfo',W.BOOL,W.HANDLE,C.POINTER(Mem),W.DWORD)
query=bind(NT,'NtQueryInformationProcess',W.LONG,W.HANDLE,W.ULONG,C.c_void_p,W.ULONG,C.POINTER(W.ULONG))


def ticks(ft):
    return (ft.dwHighDateTime<<32 | ft.dwLowDateTime)/10_000_000


def cmdline(handle):
    length=W.ULONG()
    query(handle,60,None,0,C.byref(length))
    if not 0<length.value<131072:return ''
    b=C.create_string_buffer(length.value)
    if query(handle,60,b,len(b),C.byref(length))!=0:return ''
    s=UString.from_buffer(b)
    if not s.ptr or not C.addressof(b)<=s.ptr<=C.addressof(b)+len(b)-s.length:return ''
    return C.wstring_at(s.ptr,s.length//2)


def processes():
    handle=snapshot(2,0)
    if handle==C.c_void_p(-1).value:raise C.WinError()
    rows={}
    try:
        e=Entry();e.size=C.sizeof(e)
        valid=first(handle,C.byref(e))
        while valid:
            rows[e.pid]=dict(name=e.name,parent=e.parent)
            valid=next_entry(handle,C.byref(e))
    finally:close(handle)
    return rows


def stats(pid,with_cmd=False):
    h=op(0x1000,False,pid)
    if not h:return {}
    try:
        values=[W.FILETIME() for _ in range(4)]
        memory=Mem();memory.cb=C.sizeof(memory)
        result={}
        if times(h,*(C.byref(x) for x in values)):
            result.update(created=ticks(values[0])-11644473600,cpu=ticks(values[2])+ticks(values[3]))
        if mem(h,C.byref(memory),memory.cb):result['rss']=memory.rss
        if with_cmd:result['cmd']=cmdline(h)
        return result
    finally:close(h)


class FmtValue(C.Structure):
    _fields_=[('status',W.DWORD),('value',C.c_double)]


class CounterItem(C.Structure):
    _fields_=[('name',W.LPWSTR),('reading',FmtValue)]


class Gpu:
    def __init__(self):
        self.h=W.HANDLE();self.c=W.HANDLE()
        create=bind(PDH,'PdhOpenQueryW',W.LONG,W.LPCWSTR,C.c_size_t,C.POINTER(W.HANDLE))
        add=bind(PDH,'PdhAddEnglishCounterW',W.LONG,W.HANDLE,W.LPCWSTR,C.c_size_t,C.POINTER(W.HANDLE))
        self.collect=bind(PDH,'PdhCollectQueryData',W.LONG,W.HANDLE)
        self.array=bind(PDH,'PdhGetFormattedCounterArrayW',W.LONG,W.HANDLE,W.DWORD,C.POINTER(W.DWORD),C.POINTER(W.DWORD),C.c_void_p)
        self.ready=create(None,0,C.byref(self.h))==0 and add(self.h,r'\GPU Engine(*)\Utilization Percentage',0,C.byref(self.c))==0
        if self.ready:self.collect(self.h)

    def sample(self):
        if not self.ready or self.collect(self.h)!=0:return None
        n=W.DWORD();count=W.DWORD()
        self.array(self.c,0x200,C.byref(n),C.byref(count),None)
        if not n.value:return None
        b=C.create_string_buffer(n.value)
        if self.array(self.c,0x200,C.byref(n),C.byref(count),b)!=0:return None
        result={}
        for row in (CounterItem*count.value).from_buffer(b):
            match=re.match(r'pid_(\d+)_(.+)',row.name or '')
            if match and row.reading.status in (0,1):
                result[int(match[1]),match[2]]=row.reading.value
        return result

    def close(self):
        if self.h:bind(PDH,'PdhCloseQuery',W.LONG,W.HANDLE)(self.h)
