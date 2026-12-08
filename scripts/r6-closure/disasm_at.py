import pefile, capstone, sys
img=sys.argv[1]; spans=[(int(a,16),int(b,16)) for a,b in (s.split('-') for s in sys.argv[2:])]
pe=pefile.PE(img, fast_load=True)
md=capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_64)
for a,b in spans:
    data=pe.get_data(a, b-a)
    print('---- rva %x..%x'%(a,b))
    for i in md.disasm(data, a):
        print('  %8x: %-28s %s %s'%(i.address, i.bytes.hex()[:28], i.mnemonic, i.op_str))
