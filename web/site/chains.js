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

// Three that each show something different. All are source-verified on Sourcify. USDT is left out
// on purpose: its `paused()` is a known misread.
export const EXAMPLES = [
  { label: 'USDC', note: 'a proxy', chain: 'ethereum', address: '0xA0b86991c6218b36c1d19D4a2e9Eb0cE3606eB48' },
  { label: 'WETH', note: 'a plain contract', chain: 'ethereum', address: '0xC02aaA39b223FE8D0A0e5C4F27eAD9083C756Cc2' },
  { label: 'WBNB', note: 'on BNB Smart Chain', chain: 'bnb', address: '0xbb4CdB9CBd36B01bD1cBaEBF2De08d9173bc095c' },
];
