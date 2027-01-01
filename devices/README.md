# Aparelhos

Uma pasta por aparelho. O sistema é o mesmo para todos.

| Ficheiro | Para quê |
|---|---|
| `device.conf` | Lido pelo sistema ao arrancar: ecrã, recorte, energia, som, rádio |
| `build.conf` | Lido pelos scripts: kernel, imagem de arranque, proteções ao gravar |
| `kernel.config` | Opções do kernel só deste aparelho, por cima de `kernel/lunar.config` |
| `patches/` | Alterações ao kernel (GPL-2.0, como o Linux) |

O sistema escolhe o ficheiro pelo `compatible` do device tree. O que lá não estiver não se usa: sem `amp` não há som, sem `battery_max_uv` pára-se de carregar mais cedo, aos 4,2 V.

Os scripts trabalham com o Mi 8 Lite; para outro, `LUNAR_DEVICE=nome scripts/…`.

## Juntar um aparelho

O guia completo está em [docs/pt/portar.md](../docs/pt/portar.md) ([English](../docs/en/porting.md), [Português do Brasil](../docs/pt-br/portar.md)). Em resumo:

1. Copiar a pasta `platina` e mudar o nome.
2. Apagar do `device.conf` tudo o que não se tenha confirmado nesse aparelho. Valores de som e de bateria errados podem estragá-lo.
3. Acertar o `build.conf`, com o nome que `fastboot getvar product` dá.
4. Guardar uma cópia da partição `boot` original no caminho de `BOOT_ORIGINAL`.
5. Experimentar com `scripts/arrancar.sh`, que não grava nada.
