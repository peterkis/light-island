import ctypes as C
from ctypes import wintypes as W
u=C.WinDLL('user32',use_last_error=True)
u.CreateWindowExW.restype=W.HWND
u.CreateWindowExW.argtypes=[W.DWORD,W.LPCWSTR,W.LPCWSTR,W.DWORD,C.c_int,C.c_int,C.c_int,C.c_int,W.HWND,W.HMENU,W.HINSTANCE,C.c_void_p]
u.GetWindowLongPtrW.restype=C.c_ssize_t
u.GetWindowLongPtrW.argtypes=[W.HWND,C.c_int]
u.SetWindowLongPtrW.argtypes=[W.HWND,C.c_int,C.c_ssize_t]
u.SetWindowLongPtrW.restype=C.c_ssize_t
u.DestroyWindow.argtypes=[W.HWND]
u.SetWindowPos.argtypes=[W.HWND,W.HWND,C.c_int,C.c_int,C.c_int,C.c_int,W.UINT]
for states in ([0x200000,0x80000],[0x200000,0,0x80000],[0x200000,0x280000,0x80000],[0x80000,0x200000,0x80000]):
 h=u.CreateWindowExW(0x08000088|states[0],'STATIC','',0x80000000,0,0,32,32,None,None,None,None)
 assert h
 print('init',hex(u.GetWindowLongPtrW(h,-20)))
 for s in states[1:]:
  C.set_last_error(0)
  a=u.SetWindowLongPtrW(h,-20,0x08000088|s)
  print('new',hex(s),hex(a),C.get_last_error(),hex(u.GetWindowLongPtrW(h,-20)),u.SetWindowPos(h,None,0,0,0,0,0x37),hex(u.GetWindowLongPtrW(h,-20)))
 assert u.DestroyWindow(h)
