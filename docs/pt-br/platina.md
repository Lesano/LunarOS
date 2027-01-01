# Xiaomi Mi 8 Lite: o que se sabe

[English](../en/platina.md) · [Português de Portugal](../pt/platina.md)

Estado a 1 de janeiro de 2027. "Confirmado" quer dizer visto no celular verdadeiro.

## Peças

| Peça | Estado | Notas |
|---|---|---|
| Tela | Confirmado | Tianma NT36672A, 1080×2280. Driver `msm`, em módulo. Há unidades com painel BOE e toque Synaptics: não servem |
| Toque | Confirmado | Novatek, no mesmo chip do painel: reiniciar um apaga o outro |
| Bateria e carga | Confirmado | Limitada a 1 A. Para de carregar fora dos 5 a 45 °C e acima de 4,43 V. Sem carga rápida |
| Wi-Fi | Confirmado | WCN3990, 2,4 e 5 GHz. Roda dentro do modem: se ele reinicia, o Wi-Fi cai |
| Bluetooth | Em parte | Testado com um teclado. Falta testar o botão que o reinicia, na página Hardware |
| Alto-falante | Confirmado, baixo de propósito | TFA9894 sem proteção nem reforço: limite de −24 dBFS no programa |
| Vibração e lanterna | Confirmado | |
| USB | Confirmado | Terminal e arquivos (MTP), só com o celular desbloqueado |
| Sono profundo | Confirmado antes do driver dos dados móveis | Cerca de 34 mA. **Falta medir outra vez** com o IPA ligado |
| Chip SIM, PIN, sinal, 2G e 4G | Confirmado, em testes | Registra-se primeiro em 2G e passa a 4G depois de 30 a 45 s |
| Mensagens, dados e ligações | Por fazer | A interface `rmnet_ipa0` já existe |
| Chip gráfico | Experiência | Ver abaixo |
| Câmeras, microfone, fones USB-C, sensores e GPS | Por fazer | |
| Leitor de impressões digitais | Por fazer | Fica para o fim: as linhas dele são compartilhadas com a zona segura. Não mexer no barramento sem cuidado |

## Velocidade do processador

Roda perto dos 600 MHz, a velocidade em que o bootloader o deixa. Para ir mais rápido é preciso um driver que também manda nas tensões. Não se mudou nada: é um risco a tomar de propósito, com os valores que a Qualcomm gravou em cada chip e um degrau pequeno de cada vez. É o maior travão do navegador.

## Chip gráfico

O Adreno 512 funcionou em uma imagem de teste, até 266 MHz e sem mudar tensões: pôr `&adreno_gpu` e `&gpucc` a `"okay"`, tirar as velocidades mais altas de `gpu_sdm660_opp_table` e carregar `a530_pm4.fw`, `a530_pfp.fw` e `a512_zap.*` da partição `vendor` do próprio celular para `/lib/firmware/qcom`. Ainda não há driver para a alimentação dele.

## Navegador

O WebKitGTK do Alpine abriu páginas no celular. Uma página simples rodou a 61 imagens por segundo com o chip gráfico e a 44 sem ele. A Wikipédia ficou perto das 10 das duas maneiras, com o chip gráfico quase parado, por isso o limite deve ser o processador. Um site de notícias pesado não acabou em 25 segundos.

## Modem

- Pede os arquivos e o armazenamento por QRTR. Quem responde é `init/src/modem.rs`: as partições abrem só para leitura, e o que ele grava fica em RAM.
- É preciso ler três canais de diagnóstico, senão o modem se reinicia.
- A peça dos dados (IPA 2.6L) precisa de driver, senão o modem reinicia ao sair do 4G. O `0002-ipa2-lite.patch` resolveu isso aqui: desligar a rede em pleno 4G não o reinicia mais.
- O rádio começa desligado. Depois de haver cartão, é preciso ativar uma sessão (mensagem UIM `0x38`) antes de se poder dar o PIN.
- **O PIN só se experimenta uma vez por cada vez que a pessoa o escreve.** Ao desligar o rádio o cartão se bloqueia, por isso o serviço guarda o PIN aceito só na memória, para o mesmo cartão, e só o volta a usar com as três tentativas inteiras.

## Projetos úteis

- [sdm660-mainline](https://github.com/sdm660-mainline/linux): o kernel usado aqui.
- [pmos_platina](https://github.com/Lesano/pmos_platina): postmarketOS para este celular, com patches do painel, chip gráfico, câmera traseira, microfone e sensores.
- [cheip-os](https://github.com/cheipstudio-cmyk/cheip-os), pasta `devices/xiaomi-wayne/kernel`: patches para o Mi 6X, com o mesmo processador: dados móveis, velocidade do processador, câmeras, sensores e carga rápida. Vários dizem que não foram experimentados em um celular.

## A seguir, por ordem

1. Medir o sono com o driver dos dados móveis e só depois gravar.
2. Mensagens (serviço QMI WMS), dados móveis e ligações.
3. Decidir a velocidade do processador; só depois o navegador.
4. Atualizações sem computador; microfone, fones e câmeras; impressão digital no fim.
5. Todo o repositório em inglês, com as duas versões em português.
