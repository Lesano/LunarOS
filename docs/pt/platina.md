# Xiaomi Mi 8 Lite: o que se sabe

[English](../en/platina.md) · [Português do Brasil](../pt-br/platina.md)

Estado a 1 de janeiro de 2027. "Confirmado" quer dizer visto no telemóvel verdadeiro.

## Peças

| Peça | Estado | Notas |
|---|---|---|
| Ecrã | Confirmado | Tianma NT36672A, 1080×2280. Controlador `msm`, em módulo. Há unidades com painel BOE e toque Synaptics: não servem |
| Toque | Confirmado | Novatek, no mesmo chip do painel: reiniciar um apaga o outro |
| Bateria e carga | Confirmado | Limitada a 1 A. Pára fora dos 5 a 45 °C e acima de 4,43 V. Sem carga rápida |
| Wi-Fi | Confirmado | WCN3990, 2,4 e 5 GHz. Corre dentro do modem: se ele reinicia, o Wi-Fi cai |
| Bluetooth | Em parte | Testado com um teclado. Falta testar o botão que o reinicia, na página Hardware |
| Altifalante | Confirmado, baixo de propósito | TFA9894 sem proteção nem reforço: limite de −24 dBFS no programa |
| Vibração e lanterna | Confirmado | |
| USB | Confirmado | Terminal e ficheiros (MTP), só com o telemóvel desbloqueado |
| Sono profundo | Confirmado antes do controlador dos dados móveis | Cerca de 34 mA. **Falta medir outra vez** com o IPA ligado |
| Cartão SIM, PIN, sinal, 2G e 4G | Confirmado, em testes | Regista-se primeiro em 2G e passa a 4G ao fim de 30 a 45 s |
| Mensagens, dados e chamadas | Por fazer | A ligação `rmnet_ipa0` já existe |
| Chip gráfico | Experiência | Ver em baixo |
| Câmaras, microfone, auscultadores USB-C, sensores e GPS | Por fazer | |
| Leitor de impressões digitais | Por fazer | Fica para o fim: as linhas dele são partilhadas com a zona segura. Não mexer no barramento sem cuidado |

## Velocidade do processador

Corre perto dos 600 MHz, a velocidade em que o bootloader o deixa. Para ir mais depressa é preciso um controlador que também manda nas tensões. Não se mudou nada: é um risco a tomar de propósito, com os valores que a Qualcomm gravou em cada chip e um degrau pequeno de cada vez. É o maior travão do navegador.

## Chip gráfico

O Adreno 512 funcionou numa imagem de teste, até 266 MHz e sem mudar tensões: pôr `&adreno_gpu` e `&gpucc` a `"okay"`, tirar as velocidades mais altas de `gpu_sdm660_opp_table` e carregar `a530_pm4.fw`, `a530_pfp.fw` e `a512_zap.*` da partição `vendor` do próprio telemóvel para `/lib/firmware/qcom`. Ainda não há controlador para a alimentação dele.

## Navegador

O WebKitGTK do Alpine abriu páginas no telemóvel. Uma página simples correu a 61 imagens por segundo com o chip gráfico e a 44 sem ele. A Wikipédia ficou perto das 10 das duas maneiras, com o chip gráfico quase parado, por isso o limite deve ser o processador. Um site de notícias pesado não acabou em 25 segundos.

## Modem

- Pede os ficheiros e o armazenamento por QRTR. Quem responde é `init/src/modem.rs`: as partições abrem só para leitura, e o que ele grava fica em RAM.
- É preciso ler três canais de diagnóstico, senão o modem reinicia-se.
- A peça dos dados (IPA 2.6L) precisa de controlador, senão o modem reinicia ao sair do 4G. O `0002-ipa2-lite.patch` resolveu-o aqui: desligar a rede em pleno 4G já não o reinicia.
- O rádio começa desligado. Depois de haver cartão, é preciso ativar uma sessão (mensagem UIM `0x38`) antes de se poder dar o PIN.
- **O PIN só se experimenta uma vez por cada vez que a pessoa o escreve.** Ao desligar o rádio o cartão tranca-se, por isso o serviço guarda o PIN aceite só na memória, para o mesmo cartão, e só o volta a usar com as três tentativas inteiras.

## Projetos úteis

- [sdm660-mainline](https://github.com/sdm660-mainline/linux): o kernel usado aqui.
- [pmos_platina](https://github.com/Lesano/pmos_platina): postmarketOS para este telemóvel, com patches do painel, chip gráfico, câmara traseira, microfone e sensores.
- [cheip-os](https://github.com/cheipstudio-cmyk/cheip-os), pasta `devices/xiaomi-wayne/kernel`: patches para o Mi 6X, com o mesmo processador: dados móveis, velocidade do processador, câmaras, sensores e carga rápida. Vários dizem que não foram experimentados num telemóvel.

## A seguir, por ordem

1. Medir o sono com o controlador dos dados móveis e só depois gravar.
2. Mensagens (serviço QMI WMS), dados móveis e chamadas.
3. Decidir a velocidade do processador; só depois o navegador.
4. Atualizações sem computador; microfone, auscultadores e câmaras; impressão digital no fim.
5. Todo o repositório em inglês, com as duas versões em português.
