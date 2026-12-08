"""Executable map: sections, imports by DLL, export count. Headers and import tables only."""
import pefile, sys, collections, json
pe = pefile.PE(sys.argv[1], fast_load=True)
pe.parse_data_directories(directories=[pefile.DIRECTORY_ENTRY['IMAGE_DIRECTORY_ENTRY_IMPORT'], pefile.DIRECTORY_ENTRY['IMAGE_DIRECTORY_ENTRY_EXPORT']])
print('machine %#x  image %.1f MB  entry %#x  timestamp %d' % (pe.FILE_HEADER.Machine, pe.OPTIONAL_HEADER.SizeOfImage/2**20, pe.OPTIONAL_HEADER.AddressOfEntryPoint, pe.FILE_HEADER.TimeDateStamp))
for s in pe.sections:
    print('  %-9s va %#010x vsize %8.2f MB raw %8.2f MB  %s' % (s.Name.rstrip(b'\0').decode(errors='replace'), s.VirtualAddress, s.Misc_VirtualSize/2**20, s.SizeOfRawData/2**20, hex(s.Characteristics)))
imps = {}
for d in getattr(pe, 'DIRECTORY_ENTRY_IMPORT', []):
    imps[d.dll.decode()] = [(i.name.decode() if i.name else '#%d' % i.ordinal) for i in d.imports]
print('imports: %d DLLs, %d functions' % (len(imps), sum(map(len, imps.values()))))
for k, v in sorted(imps.items(), key=lambda kv: -len(kv[1])):
    print('  %4d %s' % (len(v), k))
json.dump(imps, open(sys.argv[2], 'w'), indent=1)
