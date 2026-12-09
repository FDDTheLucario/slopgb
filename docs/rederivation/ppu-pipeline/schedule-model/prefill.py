import sys
from ext import extract
rom, model = sys.argv[1], sys.argv[2]
try:
    extract(rom, model)
except Exception as e:
    print('ERR', rom, model, e)
