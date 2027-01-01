# Levar o LunarOS para outro telemóvel

[English](../en/porting.md) · [Português do Brasil](../pt-br/portar.md)

O LunarOS é um kernel Linux e três programas em Rust: `init`, `ui` e o cofre, `vault`. De um telemóvel para outro só mudam o kernel e uma pasta em `devices/`. Quase todo o trabalho está no kernel.

Até agora só corre no Xiaomi Mi 8 Lite. Este guia é o que se aprendeu com ele; noutro aparelho haverá surpresas.

## 1. O telemóvel serve?

| É preciso | Porquê |
|---|---|
| Bootloader desbloqueado | Sem isso nada arranca |
| Processador ARM de 64 bits | Os scripts só compilam para `aarch64` |
| Um kernel Linux próximo do oficial, com device tree para o aparelho | É de longe a maior parte do trabalho. Procurar no postmarketOS e nos projetos `*-mainline` |
| `fastboot boot`, ou outra forma de arrancar uma imagem da memória | Permite experimentar sem gravar nada |
| Cerca de 1 GB de RAM | É com isso que corre no emulador |

Os telemóveis de que já se falou:

| Telemóvel | Avaliação |
|---|---|
| Redmi 9T (Snapdragon 662) | O melhor candidato: 64 bits e fastboot. Ver primeiro em que estado está o kernel dele |
| Lumia 950 XL (Snapdragon 810) | 64 bits, mas não tem o bootloader do Android: falta primeiro outra forma de arrancar o Linux |
| Lumia 735 (Snapdragon 400) | 32 bits: seria preciso mudar também os scripts e a preparação do kernel |

## 2. Regras para não perder um telemóvel

1. **Cópias antes de tudo**: a `boot` original e as partições únicas de cada aparelho (`modemst1`, `modemst2`, `fsg`, `fsc`, `persist`). Sem elas perdem-se para sempre o IMEI e a calibração. Nunca as partilhar nem publicar.
2. **Arrancar da memória** (`scripts/arrancar.sh`). Só se grava uma imagem que já tenha corrido assim.
3. **Nunca escrever** nas partições do modem, EFS, `persist` ou bootloader. O LunarOS abre as do modem só para leitura e guarda em RAM o que ele grava.
4. **Nunca adivinhar valores de bateria, carga, tensão ou altifalante.** Tiram-se do device tree original do próprio aparelho. Errados, podem estragar peças.
5. Mudar uma coisa de cada vez e guardar todas as imagens que funcionaram.

## 3. Ler o device tree original

A `boot` original traz os device trees do fabricante. Procurar no ficheiro os bytes `d0 0d fe ed`, recortar cada um (o tamanho está nos quatro bytes seguintes, big-endian) e traduzi-lo:

```sh
build/kernel/scripts/dtc/dtc -I dtb -O dts original.dtb > original.dts
```

Serve para confirmar endereços, interrupções, GPIOs, painel, toque, bateria e amplificador. Outro aparelho com o mesmo processador é um bom modelo, mas só contam os valores deste.

## 4. Criar a pasta do aparelho

```sh
cp -r devices/platina devices/NOME
```

- **`build.conf`** — repositório e commit exato do kernel, `defconfig`, device tree, endereços da imagem de arranque, o nome que `fastboot getvar product` dá, o caminho da cópia da `boot` original e o tamanho da `userdata`. Sem o nome certo ou sem a cópia, os scripts recusam-se a gravar.
- **`device.conf`** — lido pelo sistema ao arrancar, escolhido pelo `compatible`. **Apagar todas as linhas que não estejam confirmadas neste aparelho.** O que falta não se usa: sem `amp` não há som; sem `battery_max_uv` a carga pára mais cedo, aos 4,2 V.
- **`kernel.config`** — opções só deste aparelho, por cima de `kernel/lunar.config`.
- **`patches/`** — alterações ao kernel, aplicadas por ordem por `build-kernel.sh`.

Para compilar, pôr `LUNAR_DEVICE=NOME` antes de cada script.

## 5. A ordem que resulta

Só se avança quando o passo anterior está sólido.

| # | Passo | Está feito quando |
|---|---|---|
| 1 | O kernel arranca, com texto no ecrã | Se leem as mensagens do kernel. Em `CMDLINE`, trocar `lunar.silencio` por `loglevel=7` |
| 2 | Imagem pelo ecrã que o bootloader deixou pronto (`simpledrm`) | Aparece o bloqueio do LunarOS |
| 3 | Terminal por USB | `scripts/telemovel.sh info` responde. Daqui em diante tudo fica mais fácil |
| 4 | Toque e botões | Se consegue desbloquear. `input` no terminal mostra o que chega |
| 5 | `userdata` formatada (`instalar-dados.sh --apagar` **apaga-a**) | As definições sobrevivem a um reinício |
| 6 | Nível da bateria e depois carga, com pouca corrente | Temperatura e tensão batem certo com um medidor ou com o sistema original |
| 7 | Controlador de ecrã a sério | O painel se desliga e liga muitas vezes seguidas |
| 8 | Firmware do modem, Wi-Fi e Bluetooth | Se liga sozinho ao desbloquear |
| 9 | Sono | Acorda sempre, e o consumo desce |
| 10 | Som, **primeiro muito baixo** | Sai limpo no volume mínimo |
| 11 | Cartão SIM, sinal, mensagens, dados e chamadas | Ver em baixo |

## 6. O que no código ainda é só do Mi 8 Lite

- `init/src/modem.rs`: modem da Qualcomm, Wi-Fi `ath10k` com WCN3990 e os caminhos do firmware. Outros rádios precisam do seu próprio caminho.
- `init/src/bt.rs`: carrega o firmware do WCN3990 da partição `bluetooth`.
- `init/src/cell.rs`: rede móvel por QMI/QRTR, para modems da Qualcomm.
- `init/src/sound.rs`: um só caminho de som e o amplificador TFA9894.
- `ui/`: ao alto, desenhada com 390 unidades de largura; a altura segue `screen`. Em ecrãs muito curtos é preciso confirmar, sobretudo a página principal das Definições.
- `ui/src/hardware.rs`: caminhos da lanterna e da vibração.

O firmware é dos fabricantes: lê-se das partições do próprio telemóvel e nunca entra no repositório.

## 7. Problemas que já se resolveram uma vez

| Sintoma | Causa no Mi 8 Lite |
|---|---|
| Ecrã preto logo depois de o kernel arrancar | Reiniciar o toque reinicia também o painel: são o mesmo chip |
| Ecrã azul ou parado ao fim de uns segundos, e o USB cai | O chip inteiro dormia com o ecrã aceso. Pôr `awake_latency_us` desde o início |
| O kernel pára quando o controlador de ecrã arranca | Estava dentro do kernel e arrancava cedo demais. É um módulo, carregado por ordem |
| O modem reinicia aos dois minutos com "Task starvation: diag" | Ninguém lia o canal de diagnóstico dele |
| O modem reinicia ao sair do 4G com "IPA Assert … init_done" e leva o Wi-Fi atrás | A peça dos dados (IPA) não tinha controlador: `0002-ipa2-lite.patch` |
| O USB não volta depois de tirar o cabo | O serviço tinha tomado `/dev/ttyGS0` como terminal de controlo e morria ao desligar. Abrir com `O_NOCTTY` |
| O cartão SIM está lá mas aparece "estragado" ou nunca fica pronto | O rádio começa desligado, e o modem não usa nenhum cartão até se ativar uma sessão |
| O processador de som rebenta ao arrancar | Só se liga depois de o modem estar a correr |

Registos: `dmesg`, `lunar modem`, `lunar cell`, `lunar wifi` e `/data/sistema.log`, que sobrevive aos reinícios.

## 8. Antes de dizer que está pronto

- [ ] 20 reinícios seguidos e uma noite a dormir
- [ ] O ecrã a desligar e ligar 50 vezes
- [ ] Uma carga completa, a vigiar a temperatura
- [ ] O Wi-Fi volta depois do sono; o USB volta depois de tirar o cabo
- [ ] O regresso à `boot` original foi mesmo experimentado
- [ ] O `README.md` diz o que **não** funciona
