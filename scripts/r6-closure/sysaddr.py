import pefile, sys
for dll, rvas in (('C:/Windows/System32/KERNELBASE.dll',[0x8cca1,0x1427f,0x8cc17]),('C:/Windows/System32/ntdll.dll',[0x166a64,0xd3194,0x166464,0xd3160])):
    pe=pefile.PE(dll, fast_load=True); pe.parse_data_directories(directories=[pefile.DIRECTORY_ENTRY['IMAGE_DIRECTORY_ENTRY_EXPORT']])
    ex=sorted((e.address,(e.name or b'?').decode()) for e in pe.DIRECTORY_ENTRY_EXPORT.symbols)
    for r in rvas:
        best=max((a,n) for a,n in ex if a<=r)
        print(dll.split('/')[-1], hex(r), '->', best[1], '+', hex(r-best[0]))
