# LunarOS

Um sistema próprio para o **Xiaomi Mi 8 Lite** (`platina`, Snapdragon 660): kernel Linux, com arranque, interface, Wi-Fi e apps escritos de raiz em Rust.

![Quatro formas de desbloquear: aurora boreal, raios de luz, fecho e gatinho](docs/desbloquear.png)

> **Experimental.** Podes experimentá-lo só na memória, com `fastboot boot`, sem gravar nada. Precisa de bootloader desbloqueado e só serve para este modelo. Usa por tua conta e risco.

## Documentação

| | Português | English | Português do Brasil |
|---|---|---|---|
| Levar para outro telemóvel | [portar](docs/pt/portar.md) | [porting](docs/en/porting.md) | [portar](docs/pt-br/portar.md) |
| Preparar o computador, compilar e testar | [desenvolver](docs/pt/desenvolver.md) | [development](docs/en/development.md) | [desenvolver](docs/pt-br/desenvolver.md) |
| O que se sabe do Mi 8 Lite, e o que falta | [platina](docs/pt/platina.md) | [platina](docs/en/platina.md) | [platina](docs/pt-br/platina.md) |

## Capturas

Todas tiradas do próprio telemóvel. Ainda não mostram a Galeria, os Ficheiros nem os widgets mais recentes.

**O mesmo sistema, com três visuais**
![Visuais Serra, Lua em modo claro e Eclipse, no bloqueio e no início](docs/visuais.png)

**Personalização**
![Páginas de fundos, relógio, cores, ícones e barra de estado](docs/personalizar.png)

**Início, apps, multitarefa e Terminal**
![Início, lista de apps, multitarefa e htop no Terminal](docs/sistema.png)

**Primeiro arranque: a lua que cumprimenta, o idioma e o gatinho que mostra o menu**

![A lua a piscar um olho, a página do idioma e da hora, o gatinho com confetes e a explicação do menu](docs/primeiro-arranque.png)

**Definições rápidas, formas de desbloquear e menu de desligar**
![Definições rápidas, a página que as arruma, as treze formas de desbloquear e o menu de desligar](docs/painel.png)

## O que já funciona

- Ecrã, toque, brilho, bateria e botões
- Início com páginas, pastas e quinze widgets onde se quiser, ou em Órbita, com as apps a rodar à volta da lua; lista de apps com pesquisa
- Multitarefa, definições rápidas que se arrumam à vontade, com dezanove botões à escolha, ecrã de bloqueio com PIN, toques ou desenho, treze formas de desbloquear, da aurora boreal ao gatinho que pede festas
- Avisos que crescem a partir do recorte da câmara
- Personalização: oito fundos, doze relógios para o bloqueio e para o início (com a fase real da lua, por palavras, em órbita…), cor de destaque, ícones e menus translúcidos, oito estilos de bateria, barra de estado e modo claro
- Carga da bateria até 1 A, parada fora dos 5 a 45 °C, com ecrã próprio quando se carrega desligado
- Lanterna e vibração
- Sons do sistema: cada forma de desbloquear tem o seu, e há arranque, carregador, teclas, volume e notas leves ao mexer no bloqueio; modos som, vibração e silêncio. O volume tem um limite baixo, porque falta a proteção do altifalante
- Nove animações ao ligar, à escolha
- Gesto de voltar nos lados do ecrã
- Wi-Fi com WPA2 (testado em 2,4 e 5 GHz, com preferência pelos 5), endereço e hora automáticos; cada rede tem as suas informações, endereço à mão e "esquecer"
- Português de Portugal, português do Brasil e inglês, com 20 fusos horários; os textos estão todos em `ui/src/textos.txt`
- Repor o telemóvel como no primeiro dia, em Definições → Sobre
- Preparação da primeira vez: idioma, hora, Wi-Fi, aspeto, ecrã inicial, relógio, código e gestos
- Página Hardware: o estado de cada peça, com testes do altifalante, da vibração e da lanterna, e um botão que reinicia o Wi-Fi e o Bluetooth (a parte do Bluetooth ainda não foi testada no aparelho)
- Bluetooth: teclados, ratos e comandos (só o teclado foi testado com um aparelho verdadeiro), com esquemas português, brasileiro e americano
- Controlador de ecrã próprio: o painel desliga-se mesmo, e a imagem troca sem cortes
- Sono profundo: com o ecrã apagado e sem cabo, o telemóvel gasta cerca de 34 mA (medido antes de a rede móvel existir)
- Menu de desligar com reinício no recovery, em fastboot ou só da interface
- Suspensão com o ecrã apagado e sem cabo
- Modo de voo e silêncio
- **Rede móvel, em testes:** cartão SIM com PIN, operadora, sinal, 2G e 4G. Ainda não há mensagens, dados nem chamadas
- Ecrã que se apaga e bloqueia sozinho, com tempos à escolha
- Notas, Calendário, Calculadora, Relógio, Ficheiros, Galeria e Terminal
- **Ficheiros:** pastas, copiar, mover, mudar o nome e um lixo de onde se recupera
- **Galeria:** JPEG, PNG e WebP, com aproximar por dois toques, e qualquer fotografia como fundo do bloqueio ou do início
- **Ficheiros pelo cabo (MTP):** o telemóvel aparece no Windows como qualquer outro, e só mostra os ficheiros enquanto está desbloqueado
- **Dados cifrados:** ficheiros, notas, calendário e palavras-passe do Wi-Fi ficam cifrados (AES-256) com uma chave protegida pelo código. Sem código a chave fica livre, e a cifra não protege
- Captura do ecrã por um botão rápido, ou com ligar + volume para baixo
- Programas do Alpine Linux no Terminal, com `apk add`

## O que ainda não funciona

- Navegador. O WebKit já abriu páginas no aparelho, numa experiência, mas devagar: o processador ainda corre perto dos 600 MHz e o chip gráfico não está ligado
- Música, microfone, auscultadores USB-C, câmara, leitor de impressões digitais, som por Bluetooth, chamadas, mensagens e dados móveis
- Carga rápida
- Com código, o acesso por USB só existe com o telemóvel desbloqueado. Mas o bootloader está aberto: quem tiver o telemóvel na mão pode trocar o sistema por outro que espie o código. A cifra protege o que lá está guardado, não substitui um arranque verificado

## Como está organizado

| Pasta | Conteúdo |
|---|---|
| `init/` | Primeiro processo: arranque, serviços, modem, Wi-Fi, Bluetooth, armazenamento e comandos `lunar` |
| `ui/` | Interface e apps, desenhadas directamente no ecrã (DRM) |
| `vault/` | Cofre: a cifra dos dados, o código e as operações sobre ficheiros |
| `devices/` | O que é de cada aparelho: ecrã, energia, som, kernel e gravação ([como juntar um](devices/README.md)) |
| `device/` | Leitura desses ficheiros pelo sistema |
| `kernel/` | Opções do kernel comuns a todos |
| `scripts/` | Compilar, arrancar e testar |

## Compilar

Feito em Ubuntu no WSL2. São precisos o Rust com o alvo `aarch64-unknown-linux-musl`, o `gcc-aarch64-linux-gnu` e as ferramentas habituais para compilar o kernel.

```sh
scripts/obter-kernel.sh      # só da primeira vez
scripts/build-kernel.sh
scripts/build-initramfs.sh   # descarrega também o BusyBox e a base do Alpine
scripts/build-bootimg.py     # cria build/boot.img
```

O `scripts/run-qemu.sh` corre o sistema no computador. Espera o QEMU em `third_party/host/root`. Os testes estão em `scripts/test-*.py`.

## Arrancar no telemóvel

Com o telemóvel em FASTBOOT:

```sh
fastboot boot build/boot.img
```

Não grava nada: ao reiniciar volta o que lá estava. O `scripts/arrancar.sh` faz o mesmo a partir do WSL, com o fastboot em `C:\platform-tools`.

Para o LunarOS arrancar sozinho ao ligar, `scripts/gravar-boot.sh` grava-o na partição `boot` (só nessa). **Substitui o arranque do Android**, por isso o script exige primeiro uma cópia da `boot` original em `build/copia/boot-original.img`; com `--repor` volta a pô-la.

**`scripts/instalar-dados.sh --apagar` apaga todos os dados do Android** (a partição `userdata`) para o LunarOS poder guardar ficheiros. Sem isso o sistema arranca, mas não guarda nada.

## Créditos

- Dados móveis (IPA 2.6L): controlador de Vladimir Lypak e Sireesh Kodali, trazido por ZXlieC, XerlB e [cheip-os](https://github.com/cheipstudio-cmyk/cheip-os)
- Kernel: [sdm660-mainline](https://github.com/sdm660-mainline/linux). As alterações em `devices/*/patches` seguem a licença do kernel, GPL-2.0
- [BusyBox](https://busybox.net) e [Alpine Linux](https://alpinelinux.org), descarregados ao compilar
- Letras [Inter](https://rsms.me/inter/) e [JetBrains Mono](https://www.jetbrains.com/lp/mono/), com licença OFL (em `ui/fonts`)
- Firmware do modem, do Wi-Fi e do Bluetooth: lido do próprio telemóvel, não está incluído aqui

## Licença

O código do LunarOS é livre, com a licença [GPL-3.0 ou posterior](LICENSE): podes usá-lo, estudá-lo e alterá-lo, e quem distribuir uma versão alterada tem de partilhar também o código dela.

As excepções são as alterações ao kernel, em `devices/*/patches` (GPL-2.0, como o Linux), e as letras, em `ui/fonts` (OFL).
