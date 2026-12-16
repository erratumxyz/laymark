// The chains the page can read from, and the keyless public RPC endpoints it asks, in order.
// Every endpoint answers a browser's CORS preflight for a page on erratumxyz.github.io; one that
// does not is not listed. Bytecode paste needs none of them.

export const CHAINS = [
  {
    id: 'ethereum',
    name: 'Ethereum',
    rpcs: [
      'https://ethereum-rpc.publicnode.com',
      'https://mainnet.gateway.tenderly.co',
      'https://eth.drpc.org',
    ],
  },
  {
    id: 'base',
    name: 'Base',
    rpcs: [
      'https://base-rpc.publicnode.com',
      'https://base.gateway.tenderly.co',
      'https://mainnet.base.org',
    ],
  },
  {
    id: 'arbitrum',
    name: 'Arbitrum One',
    rpcs: [
      'https://arbitrum-one-rpc.publicnode.com',
      'https://arbitrum.gateway.tenderly.co',
      'https://arb1.arbitrum.io/rpc',
    ],
  },
  {
    id: 'optimism',
    name: 'Optimism',
    rpcs: [
      'https://optimism-rpc.publicnode.com',
      'https://optimism.gateway.tenderly.co',
      'https://mainnet.optimism.io',
    ],
  },
  {
    id: 'bnb',
    name: 'BNB Smart Chain',
    rpcs: [
      'https://bsc-rpc.publicnode.com',
      'https://bnb.gateway.tenderly.co',
      'https://bsc-dataseed2.bnbchain.org',
    ],
  },
];

export const chainById = (id) => CHAINS.find((c) => c.id === id);

// Verified contracts only (each is source-verified on Sourcify). USDT is left out on purpose: its
// `paused()` is a known misread.
export const EXAMPLES = [
  { label: 'WETH', chain: 'ethereum', address: '0xC02aaA39b223FE8D0A0e5C4F27eAD9083C756Cc2' },
  { label: 'USDC proxy', chain: 'ethereum', address: '0xA0b86991c6218b36c1d19D4a2e9Eb0cE3606eB48' },
  {
    label: 'USDC V2.2 implementation',
    chain: 'ethereum',
    address: '0x43506849D7C04F9138D1A2050bbF3A0c054402dd',
  },
  { label: 'USDC', chain: 'base', address: '0x833589fCD6eDb6E08f4c7C32D4f71b54bdA02913' },
  { label: 'WETH', chain: 'arbitrum', address: '0x82aF49447D8a07e3bd95BD0d56f35241523fBab1' },
  { label: 'WETH', chain: 'optimism', address: '0x4200000000000000000000000000000000000006' },
  { label: 'WBNB', chain: 'bnb', address: '0xbb4CdB9CBd36B01bD1cBaEBF2De08d9173bc095c' },
];
