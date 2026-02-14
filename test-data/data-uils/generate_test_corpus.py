#!/usr/bin/env python3
"""
Markov Text Corpus Generator
Creates varied text files of reasonable size for testing search/similarity functions.
Each file has distinct thematic content based on different seed vocabularies.
"""

import os
import random
import zipfile
from typing import List, Dict, Set
from collections import defaultdict

class MarkovGenerator:
    """Simple Markov chain text generator"""
    
    def __init__(self, order: int = 2):
        self.order = order
        self.chain: Dict[tuple, List[str]] = defaultdict(list)
        self.start_tokens: List[tuple] = []
    
    def train(self, text: str) -> None:
        """Train the Markov chain on input text"""
        words = text.split()
        if len(words) < self.order + 1:
            return
        
        # Build chain
        for i in range(len(words) - self.order):
            state = tuple(words[i:i + self.order])
            next_word = words[i + self.order]
            self.chain[state].append(next_word)
            
            # Track sentence starts (capitalized words)
            if i == 0 or words[i][0].isupper():
                self.start_tokens.append(state)
    
    def generate(self, min_words: int = 100, max_words: int = 300) -> str:
        """Generate text of specified length"""
        if not self.chain:
            return ""
        
        target_length = random.randint(min_words, max_words)
        
        # Pick starting state
        if self.start_tokens:
            current = random.choice(self.start_tokens)
        else:
            current = random.choice(list(self.chain.keys()))
        
        output = list(current)
        
        for _ in range(target_length - self.order):
            if current not in self.chain:
                # Dead end, pick new random state
                if self.start_tokens:
                    current = random.choice(self.start_tokens)
                else:
                    current = random.choice(list(self.chain.keys()))
                continue
            
            next_word = random.choice(self.chain[current])
            output.append(next_word)
            current = tuple(output[-self.order:])
        
        return ' '.join(output)


# Thematic vocabularies for generating distinct content
THEME_VOCABULARIES = {
    "entropy": {
        "nouns": ["disorder", "chaos", "decay", "dissipation", "randomness", "uncertainty", 
                  "thermodynamics", "irreversibility", "information", "complexity", "system",
                  "equilibrium", "gradient", "flow", "state", "measure"],
        "verbs": ["increases", "flows", "dissipates", "degrades", "measures", "defines",
                  "governs", "drives", "determines", "constrains", "maximizes"],
        "adjectives": ["disordered", "chaotic", "irreversible", "statistical", "thermal",
                      "maximal", "minimal", "increasing", "fundamental", "universal"],
        "context": "The second law governs all physical processes. Heat flows from hot to cold. "
                   "Disorder increases over time. Energy becomes less available for work. "
                   "Information and entropy are deeply connected."
    },
    
    "resonance": {
        "nouns": ["frequency", "amplitude", "oscillation", "harmonic", "wave", "vibration",
                 "coupling", "mode", "spectrum", "peak", "response", "energy", "transfer"],
        "verbs": ["oscillates", "resonates", "couples", "transfers", "amplifies", "dampens",
                 "vibrates", "harmonizes", "peaks", "synchronizes", "excites"],
        "adjectives": ["resonant", "harmonic", "coupled", "oscillatory", "periodic", "coherent",
                      "sympathetic", "tuned", "synchronized", "modal"],
        "context": "Systems respond to driving frequencies. Natural modes dominate the response. "
                   "Energy transfers efficiently at resonance. Coupled oscillators synchronize. "
                   "Damping reduces amplitude over time."
    },
    
    "fractals": {
        "nouns": ["self-similarity", "iteration", "dimension", "scaling", "pattern", "recursion",
                 "geometry", "complexity", "structure", "boundary", "set", "transformation"],
        "verbs": ["iterates", "scales", "repeats", "generates", "transforms", "recurses",
                 "emerges", "fractals", "divides", "branches", "unfolds"],
        "adjectives": ["self-similar", "recursive", "fractal", "scale-invariant", "complex",
                      "infinite", "iterative", "nested", "hierarchical", "geometric"],
        "context": "Patterns repeat at every scale. Infinite complexity emerges from simple rules. "
                   "The coastline paradox reveals fractal dimension. Julia sets iterate complex functions. "
                   "Nature exhibits fractal geometry everywhere."
    },
    
    "networks": {
        "nouns": ["node", "edge", "topology", "graph", "connectivity", "path", "hub", "cluster",
                 "degree", "centrality", "flow", "link", "structure", "neighbor", "distance"],
        "verbs": ["connects", "routes", "propagates", "links", "distributes", "flows", "bridges",
                 "clusters", "traverses", "spans", "converges", "diverges"],
        "adjectives": ["connected", "distributed", "centralized", "clustered", "sparse", "dense",
                      "hierarchical", "random", "scale-free", "small-world", "resilient"],
        "context": "Nodes connect through edges forming graphs. Information flows through networks. "
                   "Topology determines function and resilience. Small-world properties enable rapid propagation. "
                   "Hub nodes dominate scale-free networks."
    },
    
    "quantum": {
        "nouns": ["superposition", "entanglement", "decoherence", "measurement", "wavefunction",
                 "probability", "interference", "uncertainty", "state", "observable", "operator"],
        "verbs": ["superposes", "entangles", "collapses", "interferes", "measures", "evolves",
                 "decoheres", "tunnels", "observes", "commutes", "violates"],
        "adjectives": ["quantum", "superposed", "entangled", "coherent", "probabilistic",
                      "nonlocal", "uncertain", "complementary", "discrete", "unitary"],
        "context": "Particles exist in superposition until measured. Entangled systems share states nonlocally. "
                   "The uncertainty principle limits simultaneous knowledge. Measurement collapses the wavefunction. "
                   "Decoherence destroys quantum effects."
    },
    
    "complexity": {
        "nouns": ["emergence", "agent", "feedback", "adaptation", "system", "interaction",
                 "behavior", "organization", "dynamics", "pattern", "chaos", "criticality"],
        "verbs": ["emerges", "self-organizes", "adapts", "evolves", "interacts", "feeds back",
                 "cascades", "bifurcates", "exhibits", "organizes", "transitions"],
        "adjectives": ["emergent", "complex", "adaptive", "nonlinear", "dynamic", "critical",
                      "self-organizing", "collective", "robust", "evolved", "distributed"],
        "context": "Simple rules generate complex behavior. Agents interact locally producing global patterns. "
                   "Feedback loops create stability or chaos. Systems self-organize to criticality. "
                   "Emergence cannot be reduced to components."
    },
    
    "cryptography": {
        "nouns": ["cipher", "key", "plaintext", "ciphertext", "algorithm", "hash", "signature",
                 "protocol", "entropy", "authentication", "encryption", "block", "stream"],
        "verbs": ["encrypts", "decrypts", "hashes", "signs", "authenticates", "verifies",
                 "protects", "obscures", "transforms", "commits", "exchanges"],
        "adjectives": ["encrypted", "secure", "cryptographic", "authenticated", "verified",
                      "random", "one-way", "asymmetric", "symmetric", "provable", "unbreakable"],
        "context": "Encryption protects confidentiality through mathematical operations. Hash functions are one-way. "
                   "Public key cryptography enables secure exchange. Digital signatures prove authenticity. "
                   "Perfect secrecy requires truly random keys."
    },
    
    "timekeeping": {
        "nouns": ["clock", "oscillator", "synchronization", "drift", "accuracy", "precision",
                 "stratum", "reference", "atomic", "cesium", "rubidium", "GPS", "NTP"],
        "verbs": ["synchronizes", "drifts", "disciplines", "corrects", "measures", "timestamps",
                 "tracks", "calibrates", "distributes", "references", "locks"],
        "adjectives": ["synchronized", "accurate", "precise", "stable", "atomic", "disciplined",
                      "distributed", "hierarchical", "drifting", "locked", "referenced"],
        "context": "Atomic clocks define time standards. GPS satellites distribute precise timing. "
                   "Synchronization protocols correct network drift. Stratum levels form hierarchies. "
                   "Rubidium oscillators provide stability at reasonable cost."
    },
}

def generate_seed_text(theme: str, vocab: dict, sentences: int = 20) -> str:
    """Generate initial seed text from vocabulary"""
    output = [vocab["context"]]
    
    for _ in range(sentences):
        # Build sentence from vocabulary
        words = []
        
        # Start with subject (noun or adjective + noun)
        if random.random() > 0.5:
            words.append(random.choice(vocab["adjectives"]).capitalize())
            words.append(random.choice(vocab["nouns"]))
        else:
            words.append(random.choice(vocab["nouns"]).capitalize())
        
        # Add verb
        words.append(random.choice(vocab["verbs"]))
        
        # Add object/complement
        if random.random() > 0.3:
            if random.random() > 0.5:
                words.append("the")
            words.append(random.choice(vocab["adjectives"]))
        
        words.append(random.choice(vocab["nouns"]))
        
        # Sometimes add prepositional phrase
        if random.random() > 0.6:
            words.extend(["through", "the", random.choice(vocab["nouns"])])
        
        sentence = ' '.join(words) + '.'
        output.append(sentence)
    
    return ' '.join(output)

def create_themed_file(theme: str, vocab: dict, output_path: str, 
                      paragraphs: int = 5, words_per_para: tuple = (150, 250)) -> None:
    """Create a single themed text file using Markov generation"""
    
    # Generate seed text
    seed = generate_seed_text(theme, vocab, sentences=30)
    
    # Train Markov chain
    markov = MarkovGenerator(order=2)
    markov.train(seed)
    
    # Generate multiple paragraphs
    content = [f"# {theme.upper()}\n"]
    
    for _ in range(paragraphs):
        para = markov.generate(min_words=words_per_para[0], max_words=words_per_para[1])
        content.append(para + "\n")
    
    with open(output_path, 'w') as f:
        f.write('\n'.join(content))

def generate_file_names(n: int = 50) -> List[tuple]:
    """Generate thematic file names paired with themes"""
    file_data = []
    themes = list(THEME_VOCABULARIES.keys())
    
    # Distribute files across themes
    files_per_theme = n // len(themes)
    extra = n % len(themes)
    
    counter = 0
    for theme in themes:
        count = files_per_theme + (1 if counter < extra else 0)
        counter += 1
        
        for i in range(count):
            # Create varied filenames within theme
            vocab = THEME_VOCABULARIES[theme]
            noun1 = random.choice(vocab["nouns"])
            noun2 = random.choice(vocab["nouns"])
            while noun1 == noun2:
                noun2 = random.choice(vocab["nouns"])
            
            filename = f"{theme}_{noun1}_{noun2}_{i:02d}.txt"
            file_data.append((filename, theme))
    
    return file_data

def main():
    """Generate test corpus"""
    output_dir = "test_corpus"
    os.makedirs(output_dir, exist_ok=True)
    
    print("Generating test corpus with Markov-based content...")
    
    # Generate files
    file_data = generate_file_names(n=50)
    
    for filename, theme in file_data:
        file_path = os.path.join(output_dir, filename)
        vocab = THEME_VOCABULARIES[theme]
        
        # Vary paragraph count and size
        para_count = random.randint(4, 8)
        create_themed_file(theme, vocab, file_path, 
                          paragraphs=para_count, 
                          words_per_para=(120, 300))
        
        print(f"  Created: {filename} ({theme} theme)")
    
    # Create archive
    zip_name = "test_corpus.zip"
    with zipfile.ZipFile(zip_name, 'w', zipfile.ZIP_DEFLATED) as zipf:
        for filename, _ in file_data:
            file_path = os.path.join(output_dir, filename)
            zipf.write(file_path, os.path.join(output_dir, filename))
    
    print(f"\n✓ Generated {len(file_data)} files in {output_dir}/")
    print(f"✓ Created {zip_name}")
    print(f"\nThemes used: {', '.join(THEME_VOCABULARIES.keys())}")
    
    # Stats
    total_size = sum(os.path.getsize(os.path.join(output_dir, f)) 
                     for f, _ in file_data)
    print(f"Total corpus size: {total_size / 1024:.1f} KB")

if __name__ == "__main__":
    main()